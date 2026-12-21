//! Fetch community scripts only when the user opens the picker or requests a preview.

use crate::nvim_edit::terminals::launchers;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;
use tauri::State;

const LAUNCHERS_URL: &str = "https://raw.githubusercontent.com/tonisives/ovim/main/etc/launchers";
const MAX_BYTES: usize = 64 * 1024;

#[derive(Deserialize, Serialize)]
pub struct Launcher {
    name: String,
    description: String,
    file: String,
    maintainer: Option<String>,
}

#[derive(Default)]
pub struct LauncherCatalog {
    request: u64,
    files: HashSet<String>,
    preview: Option<(String, String)>,
}

impl LauncherCatalog {
    fn begin(&mut self) -> u64 {
        self.request += 1;
        self.preview = None;
        self.request
    }

    // A cancelled dialog can still have an HTTP request in flight.
    fn check_current(&self, request: u64) -> Result<(), String> {
        if self.request != request {
            return Err("A newer request replaced this download.".into());
        }
        Ok(())
    }

    fn reviewed(&self, file: &str, source: &str) -> Result<&str, String> {
        match &self.preview {
            Some((name, text)) if name == file && text == source => Ok(text),
            _ => Err("The script changed. Preview it again before installing.".into()),
        }
    }
}

async fn download(file: &str) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(format!("{LAUNCHERS_URL}/{file}"))
        .send()
        .await
        .map_err(|_| "Couldn’t reach GitHub. Check your connection and try again.")?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub returned HTTP {}.",
            response.status().as_u16()
        ));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Download interrupted.")?
    {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err("The download exceeds 64 KB.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| "Expected UTF-8 text from GitHub.".into())
}

fn parse_catalog(json: &str) -> Result<Vec<Launcher>, String> {
    let entries: Vec<Launcher> =
        serde_json::from_str(json).map_err(|_| "Invalid launcher list.")?;
    let mut files = HashSet::new();
    for entry in &entries {
        if !launchers::valid_name(&entry.file)
            || !files.insert(&entry.file)
            || entry.name.trim().is_empty()
        {
            return Err("Invalid launcher entry.".into());
        }
    }
    Ok(entries)
}

#[tauri::command]
pub fn installed_launchers() -> Result<Vec<String>, String> {
    launchers::installed(&launchers::directory()?).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn community_launchers(
    catalog: State<'_, Mutex<LauncherCatalog>>,
) -> Result<Vec<Launcher>, String> {
    let request = catalog.lock().unwrap().begin();
    let entries = parse_catalog(&download("launchers.json").await?)?;
    let mut catalog = catalog.lock().unwrap();
    catalog.check_current(request)?;
    catalog.files = entries.iter().map(|entry| entry.file.clone()).collect();
    Ok(entries)
}

#[tauri::command]
pub async fn preview_launcher(
    catalog: State<'_, Mutex<LauncherCatalog>>,
    file: String,
) -> Result<String, String> {
    let request = {
        let mut catalog = catalog.lock().unwrap();
        if !catalog.files.contains(&file) {
            return Err("This script is no longer listed. Reopen Community scripts.".into());
        }
        catalog.begin()
    };
    let source = download(&file).await?;
    if !source.starts_with("#!") || source.contains('\0') {
        return Err("Expected a launcher script.".into());
    }
    let mut catalog = catalog.lock().unwrap();
    catalog.check_current(request)?;
    catalog.preview = Some((file, source.clone()));
    Ok(source)
}

#[tauri::command]
pub fn install_launcher(
    catalog: State<'_, Mutex<LauncherCatalog>>,
    file: String,
    source: String,
) -> Result<String, String> {
    // Only install the bytes downloaded for this preview, even if main has changed.
    let catalog = catalog.lock().unwrap();
    let script = catalog.reviewed(&file, &source)?;
    launchers::install(&launchers::directory()?, &file, script)
        .map_err(|e| format!("Couldn’t save the launcher. {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_lists_existing_scripts() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../etc/launchers");
        let json = std::fs::read_to_string(dir.join("launchers.json")).unwrap();
        for entry in parse_catalog(&json).unwrap() {
            let script = std::fs::read_to_string(dir.join(entry.file)).unwrap();
            assert!(script.starts_with("#!") && script.len() <= MAX_BYTES);
        }
    }

    #[test]
    fn only_installs_the_previewed_source() {
        let json = r#"[{"name":"Example","description":"Test","file":"example.sh","preview":"untrusted"}]"#;
        let mut catalog = LauncherCatalog::default();
        let cancelled = catalog.begin();
        let current = catalog.begin();
        assert!(catalog.check_current(cancelled).is_err());
        assert!(catalog.check_current(current).is_ok());
        assert!(catalog.reviewed("example.sh", "untrusted").is_err());
        catalog.preview = Some(("example.sh".into(), "reviewed".into()));
        assert!(catalog.reviewed("other.sh", "reviewed").is_err());
        assert!(catalog.reviewed("example.sh", "changed").is_err());
        assert_eq!(
            catalog.reviewed("example.sh", "reviewed").unwrap(),
            "reviewed"
        );
        assert!(parse_catalog(&json.replace("example.sh", "../example.sh")).is_err());
        assert!(
            parse_catalog(&json.replace("example.sh", "https://example.com/example.sh")).is_err()
        );
    }
}
