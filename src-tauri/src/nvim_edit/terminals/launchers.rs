//! Local copies of community launchers. The original terminal-launcher.sh stays separate.

use crate::config::Settings;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub fn valid_name(name: &str) -> bool {
    name.strip_suffix(".sh").is_some_and(|stem| {
        !stem.is_empty()
            && stem
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
    })
}

pub fn directory() -> Result<PathBuf, String> {
    Settings::launcher_script_path()
        .map(|path| path.with_file_name("launchers"))
        .ok_or_else(|| "Could not determine config directory".into())
}

pub fn local_path(name: &str) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err("Invalid launcher filename".into());
    }
    let path = directory()?.join(name);
    if path.is_symlink() {
        return Err("Choose a launcher file instead of a symbolic link.".into());
    }
    Ok(path)
}

pub fn installed(dir: &Path) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        result => result?,
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if valid_name(&name) && entry.file_type()?.is_file() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Reuse an unchanged copy. A new version or a local edit gets its own filename.
pub fn install(dir: &Path, name: &str, source: &str) -> io::Result<String> {
    if !valid_name(name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid launcher filename",
        ));
    }
    fs::create_dir_all(dir)?;
    let mut script = tempfile::NamedTempFile::new_in(dir)?;
    script.write_all(source.as_bytes())?;
    script
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o700))?;

    let stem = name.trim_end_matches(".sh");
    let mut candidate = name.to_owned();
    let mut version = 1;
    loop {
        let path = dir.join(&candidate);
        match script.persist_noclobber(&path) {
            Ok(_) => return Ok(candidate),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                script = e.file;
                let meta = path.symlink_metadata()?;
                if meta.is_file()
                    && meta.permissions().mode() & 0o100 != 0
                    && meta.len() == source.len() as u64
                    && fs::read(&path)? == source.as_bytes()
                {
                    return Ok(candidate);
                }
                version += 1;
                candidate = format!("{stem}-{version}.sh");
            }
            Err(e) => return Err(e.error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_without_overwriting_local_edits() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("launchers");
        assert!(installed(&dir).unwrap().is_empty());
        let source = "#!/bin/sh\nexit 0\n";
        let first = install(&dir, "example.sh", source).unwrap();
        assert_eq!(first, "example.sh");
        let path = dir.join(&first);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        assert_eq!(install(&dir, "example.sh", source).unwrap(), first);

        fs::write(&path, "local edits").unwrap();
        assert_eq!(install(&dir, "example.sh", source).unwrap(), "example-2.sh");
        assert_eq!(fs::read_to_string(&path).unwrap(), "local edits");
        assert_eq!(installed(&dir).unwrap(), ["example-2.sh", "example.sh"]);
    }

    #[test]
    fn rejects_paths_and_skips_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "",
            ".sh",
            "../test.sh",
            "/tmp/test.sh",
            "a/b.sh",
            "a.sh?x",
            "a%2fb.sh",
        ] {
            assert!(!valid_name(name));
            assert!(install(dir.path(), name, "test").is_err());
        }
        let original = dir.path().join("original");
        fs::write(&original, "local edits").unwrap();
        std::os::unix::fs::symlink(&original, dir.path().join("example.sh")).unwrap();
        assert_eq!(
            install(dir.path(), "example.sh", "new").unwrap(),
            "example-2.sh"
        );
        assert_eq!(installed(dir.path()).unwrap(), ["example-2.sh"]);
        assert_eq!(fs::read_to_string(original).unwrap(), "local edits");
    }
}
