//! Alacritty terminal spawner

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use super::process_utils::{find_editor_pid_for_file, resolve_command_path, resolve_terminal_path};
use super::{EditorContext, SpawnInfo, TerminalSpawner, TerminalType, WindowGeometry};
use crate::config::NvimEditSettings;


pub struct AlacrittySpawner;

/// Configuration for spawning an Alacritty window
struct SpawnConfig {
    title: String,
    columns: u32,
    lines: u32,
    x: Option<i32>,
    y: Option<i32>,
    width: Option<u32>,
    height: Option<u32>,
    editor_cmd: Vec<String>,
    terminal_path: String,
}

impl SpawnConfig {
    fn new(settings: &NvimEditSettings, file_path: &str, socket_path: Option<&Path>, text_is_empty: bool, filetype: Option<&str>) -> Self {
        let editor_path = settings.editor_path();
        let resolved_editor = resolve_command_path(&editor_path);
        log::info!("Resolved editor path: {} -> {}", editor_path, resolved_editor);

        let terminal_cmd = settings.get_terminal_path();
        let terminal_path = resolve_terminal_path(&terminal_cmd);
        log::info!("Resolved terminal path: {} -> {}", terminal_cmd, terminal_path);

        // Build editor command with all args
        let mut editor_cmd = vec![resolved_editor.clone()];

        // Add socket args for nvim RPC if applicable
        if let Some(socket) = socket_path {
            if editor_path.contains("nvim") || editor_path == "nvim" {
                editor_cmd.push("--listen".to_string());
                editor_cmd.push(socket.to_string_lossy().to_string());
            }
        }

        // Add filetype command if provided (for nvim/vim)
        if let Some(ft) = filetype {
            if editor_path.contains("nvim") || editor_path.contains("vim") {
                editor_cmd.push("-c".to_string());
                editor_cmd.push(format!("set ft={}", ft));
            }
        }

        // Add editor args from settings (insert mode if text is empty)
        for arg in settings.editor_args(text_is_empty) {
            editor_cmd.push(arg.to_string());
        }

        // Add file path
        editor_cmd.push(file_path.to_string());

        Self {
            title: format!("ovim-edit-{}", std::process::id()),
            columns: 80,
            lines: 24,
            x: None,
            y: None,
            width: None,
            height: None,
            editor_cmd,
            terminal_path,
        }
    }

    fn with_geometry(mut self, geometry: Option<&WindowGeometry>) -> Self {
        if let Some(geo) = geometry {
            self.columns = (geo.width / 8).max(40);
            self.lines = (geo.height / 16).max(10);
            self.x = Some(geo.x);
            self.y = Some(geo.y);
            self.width = Some(geo.width);
            self.height = Some(geo.height);
        }
        self
    }
}

impl TerminalSpawner for AlacrittySpawner {
    fn terminal_type(&self) -> TerminalType {
        TerminalType::Alacritty
    }

    fn spawn(
        &self,
        settings: &NvimEditSettings,
        file_path: &str,
        geometry: Option<WindowGeometry>,
        socket_path: Option<&Path>,
        custom_env: Option<&HashMap<String, String>>,
        editor_context: EditorContext<'_>,
    ) -> Result<SpawnInfo, String> {
        let EditorContext { text_is_empty, filetype } = editor_context;
        let config = SpawnConfig::new(settings, file_path, socket_path, text_is_empty, filetype)
            .with_geometry(geometry.as_ref());

        // Reuse the running application, including positioned popups.
        let child = self.spawn_window(&config, custom_env)?;

        // Find editor PID
        let pid = find_editor_pid_for_file(file_path, settings.editor_process_name());
        log::info!("Found editor PID: {:?} for file: {}", pid, file_path);

        if settings.popup_mode {
            // Browser accessibility can omit geometry; this is still a popup.
            super::aerospace::float_window(&config.title);
        }
        if let Some(geo) = geometry.as_ref() {
            super::applescript_utils::set_window_bounds_by_title(
                &["alacritty", "Alacritty"], &config.title,
                geo.x, geo.y, geo.width, geo.height,
            );
        }

        Ok(SpawnInfo {
            terminal_type: TerminalType::Alacritty,
            process_id: pid,
            child,
            window_title: Some(config.title),
        })
    }
}

impl AlacrittySpawner {
    /// Reuse Alacritty's IPC server; launch a process only when IPC is unavailable.
    fn spawn_window(
        &self,
        config: &SpawnConfig,
        custom_env: Option<&HashMap<String, String>>,
    ) -> Result<Option<std::process::Child>, String> {
        let args = self.build_msg_args(config, custom_env);
        match Command::new(&config.terminal_path).args(&args).status() {
            Ok(status) if status.success() => {
                log::info!("msg create-window succeeded");
                Ok(None)
            }
            _ => {
                log::info!("msg create-window failed, falling back to regular spawn");
                self.spawn_new_process(config, custom_env).map(Some)
            }
        }
    }

    /// Build args for msg create-window command
    fn build_msg_args(
        &self,
        config: &SpawnConfig,
        custom_env: Option<&HashMap<String, String>>,
    ) -> Vec<String> {
        let mut args = vec![
            "msg".to_string(),
            "create-window".to_string(),
        ];

        args.extend(self.window_options(config));

        args.push("-e".to_string());

        // If we have custom env, wrap in a shell command
        if let Some(env) = custom_env {
            if !env.is_empty() {
                let shell_cmd = self.wrap_with_env(&config.editor_cmd, env);
                args.extend(["bash".to_string(), "-c".to_string(), shell_cmd]);
                return args;
            }
        }

        args.extend(config.editor_cmd.clone());
        args
    }

    /// Spawn a new Alacritty process directly
    fn spawn_new_process(
        &self,
        config: &SpawnConfig,
        custom_env: Option<&HashMap<String, String>>,
    ) -> Result<std::process::Child, String> {
        let mut args = self.window_options(config);
        args.push("-e".to_string());
        args.extend(config.editor_cmd.clone());

        let mut cmd = Command::new(&config.terminal_path);
        cmd.args(&args);

        if let Some(env) = custom_env {
            log::info!("Applying {} custom env vars to alacritty", env.len());
            cmd.envs(env.iter());
        }

        cmd.spawn()
            .map_err(|e| format!("Failed to spawn alacritty: {}", e))
    }

    /// Common window options for Alacritty
    fn window_options(&self, config: &SpawnConfig) -> Vec<String> {
        let mut args = vec![
            "-o".to_string(),
            format!("window.title=\"{}\"", config.title),
            "-o".to_string(),
            "window.dynamic_title=false".to_string(),
            "-o".to_string(),
            "window.startup_mode=\"Windowed\"".to_string(),
            "-o".to_string(),
            format!("window.dimensions.columns={}", config.columns),
            "-o".to_string(),
            format!("window.dimensions.lines={}", config.lines),
        ];

        // Add position if available - this positions the window at spawn time
        // avoiding the slow AppleScript animation.
        // Must use object syntax to set both x and y together, otherwise only one axis applies.
        // See: https://github.com/alacritty/alacritty/issues/7518
        // Note: Alacritty uses physical pixels, but our coordinates are in points (macOS).
        // On Retina displays, we need to multiply by the scale factor (typically 2).
        if let (Some(x), Some(y)) = (config.x, config.y) {
            // TODO: Get actual scale factor instead of assuming 2x
            let scale = 2;
            let pos_opt = format!("window.position={{x={},y={}}}", x * scale, y * scale);
            log::info!("Alacritty position option: {}", pos_opt);
            args.push("-o".to_string());
            args.push(pos_opt);
        }

        args
    }

    /// Wrap editor command with environment variable exports
    fn wrap_with_env(&self, editor_cmd: &[String], env: &HashMap<String, String>) -> String {
        let mut exports: Vec<String> = env
            .iter()
            .map(|(k, v)| format!("export {}={}", k, shell_escape(v)))
            .collect();
        exports.push(shell_escape_cmd(editor_cmd));
        let script = exports.join("; ");
        log::info!("Shell wrapper script: {}", script);
        script
    }

}

/// Result of spawning a pre-warmed Alacritty window
pub struct PrewarmSpawnResult {
    pub process_id: Option<u32>,
    pub child: Option<std::process::Child>,
    pub window_title: String,
}

impl AlacrittySpawner {
    /// Spawn a hidden, off-screen Alacritty window with nvim listening on a socket.
    /// No file is loaded yet - nvim starts with an empty buffer.
    pub fn spawn_prewarm_window(
        settings: &NvimEditSettings,
        socket_path: &std::path::Path,
    ) -> Result<PrewarmSpawnResult, String> {
        let editor_path = settings.editor_path();
        let resolved_editor = resolve_command_path(&editor_path);
        let terminal_cmd = settings.get_terminal_path();
        let terminal_path = resolve_terminal_path(&terminal_cmd);

        let title = format!("ovim-prewarm-{}", uuid::Uuid::new_v4().simple());

        // Build editor command: nvim --listen <socket> (no file)
        let editor_cmd = vec![
            resolved_editor,
            "--listen".to_string(),
            socket_path.to_string_lossy().to_string(),
        ];

        let config = SpawnConfig {
            title: title.clone(),
            columns: 80,
            lines: 24,
            x: Some(-10000),
            y: Some(-10000),
            width: Some(640),
            height: Some(384),
            editor_cmd,
            terminal_path,
        };
        let child = Self.spawn_window(&config, None)?;

        // The socket path can appear before Neovim starts accepting connections.
        let start = std::time::Instant::now();
        let nvim_pid = loop {
            if let Some(pid) = find_nvim_pid_for_socket(socket_path) {
                break pid;
            }
            if start.elapsed() >= std::time::Duration::from_secs(5) {
                return Err("Prewarm Neovim did not start listening within 5s".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };

        if super::aerospace::float_window(&title) {
            super::applescript_utils::set_window_bounds_by_title(
                &["alacritty", "Alacritty"], &title, -10000, -10000, 640, 384,
            );
        }

        Ok(PrewarmSpawnResult {
            process_id: Some(nvim_pid),
            child,
            window_title: title,
        })
    }
}

/// Find the nvim process listening on a given socket
fn find_nvim_pid_for_socket(socket_path: &std::path::Path) -> Option<u32> {
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;

    // The terminal and its editor can both have --listen in their arguments.
    // Only the socket peer is safe to track and terminate during cleanup.
    let stream = UnixStream::connect(socket_path).ok()?;
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of_val(&pid) as libc::socklen_t;
    // SAFETY: the stream owns a live descriptor and len describes the PID buffer.
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            std::ptr::addr_of_mut!(pid).cast(),
            &mut len,
        )
    };
    (result == 0 && pid > 0).then_some(pid as u32)
}

/// Escape a string for use in shell
fn shell_escape(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Build a shell command from parts
fn shell_escape_cmd(parts: &[String]) -> String {
    parts
        .iter()
        .map(|s| shell_escape(s))
        .collect::<Vec<_>>()
        .join(" ")
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prewarm_tracks_the_socket_owner() {
        let path = std::env::temp_dir().join(uuid::Uuid::new_v4().simple().to_string());
        let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let owner = find_nvim_pid_for_socket(&path);
        std::fs::remove_file(path).unwrap();
        assert_eq!(owner, Some(std::process::id()));
    }

    #[test]
    fn positioned_popup_reuses_successful_ipc_without_another_process() {
        let config = SpawnConfig {
            title: "ovim-edit-test".to_string(),
            columns: 80,
            lines: 24,
            x: Some(100),
            y: Some(200),
            width: Some(640),
            height: Some(384),
            editor_cmd: vec!["nvim".to_string()],
            terminal_path: "/usr/bin/true".to_string(),
        };
        assert!(AlacrittySpawner.spawn_window(&config, None).expect("IPC success").is_none());
        let args = AlacrittySpawner.build_msg_args(&config, None);
        assert_eq!(&args[..2], &["msg", "create-window"]);
        assert!(args.iter().any(|arg| arg == "window.position={x=200,y=400}"));
    }
}
