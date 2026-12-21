//! Run the Edit Popup launcher and wait for its IPC callback or exit.

use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

use super::process_utils::find_editor_pid_for_file_no_delay;
use super::{ensure_launcher_script, SpawnInfo, TerminalType, WindowGeometry};
use crate::config::NvimEditSettings;
use crate::launcher_callback::{self, LauncherCallback};

/// Result of running the launcher script
pub enum LauncherResult {
    /// Script handled spawning - contains the SpawnInfo
    Handled(SpawnInfo),
    /// Script wants normal terminal flow
    Fallthrough,
    /// Script failed with an error
    Error(String),
}

impl LauncherResult {
    pub fn into_standalone(self) -> Result<SpawnInfo, String> {
        match self {
            Self::Handled(info) => Ok(info),
            Self::Error(e) => Err(e),
            Self::Fallthrough => Err(
                "No fallback terminal selected. Edit the launcher script or select a terminal."
                    .into(),
            ),
        }
    }
}

/// Run the launcher script and wait for IPC callback
///
/// The script should call either:
/// - `ovim launcher-handled --session $OVIM_SESSION_ID [--pid <pid>]`
/// - `ovim launcher-fallthrough --session $OVIM_SESSION_ID`
///
/// If no callback within 10 seconds, times out with error.
pub fn run_launcher_script(
    settings: &NvimEditSettings,
    file_path: &str,
    geometry: Option<&WindowGeometry>,
    socket_path: Option<&Path>,
) -> LauncherResult {
    let script_path = match ensure_launcher_script(settings.launcher_name()) {
        Ok(p) => p,
        Err(e) => return LauncherResult::Error(e),
    };

    // Generate unique session ID
    let session_id = uuid::Uuid::new_v4().to_string();

    let editor_path = settings.editor_path();
    let legacy_process_name =
        (!settings.terminal.eq_ignore_ascii_case("custom")).then(|| settings.editor_process_name());
    let terminal = &settings.terminal;

    let width = geometry.map_or(800, |g| g.width);
    let height = geometry.map_or(600, |g| g.height);
    let x = geometry.map_or(0, |g| g.x);
    let y = geometry.map_or(0, |g| g.y);
    let socket = socket_path
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    log::info!("Running launcher script: {:?}", script_path);
    log::info!(
        "Session ID: {}, OVIM_FILE={}, OVIM_EDITOR={}, OVIM_SOCKET={}, OVIM_TERMINAL={}",
        session_id,
        file_path,
        editor_path,
        socket,
        terminal
    );

    // Register callback channel before spawning script
    let callback_rx = launcher_callback::register(session_id.clone());

    // Get the path to the ovim CLI binary from config directory
    let ovim_cli = super::get_ovim_cli_path()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "ovim".to_string());

    // Spawn the script with session ID
    let mut child = match Command::new(&script_path)
        .env("OVIM_CLI", &ovim_cli)
        .env("OVIM_SESSION_ID", &session_id)
        .env("OVIM_FILE", file_path)
        .env("OVIM_EDITOR", &editor_path)
        .env("OVIM_WIDTH", width.to_string())
        .env("OVIM_HEIGHT", height.to_string())
        .env("OVIM_X", x.to_string())
        .env("OVIM_Y", y.to_string())
        .env("OVIM_SOCKET", &socket)
        .env("OVIM_TERMINAL", terminal)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            launcher_callback::unregister(&session_id);
            return LauncherResult::Error(format!("Failed to spawn launcher script: {}", e));
        }
    };

    let script_pid = child.id();
    log::info!("Launcher script started with PID: {}", script_pid);

    // Wait for IPC callback with timeout
    let timeout = Duration::from_secs(10);
    let result = wait_for_callback_or_exit(
        callback_rx,
        &mut child,
        file_path,
        legacy_process_name,
        timeout,
    );

    launcher_callback::unregister(&session_id);
    // A blocking launcher can outlive its callback. Reap it without delaying live sync.
    if matches!(child.try_wait(), Ok(None)) {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    result
}

/// Wait for either IPC callback or script exit
fn wait_for_callback_or_exit(
    mut callback_rx: tokio::sync::oneshot::Receiver<LauncherCallback>,
    child: &mut Child,
    file_path: &str,
    legacy_process_name: Option<&str>,
    timeout: Duration,
) -> LauncherResult {
    let poll_interval = Duration::from_millis(50);
    let start = std::time::Instant::now();

    loop {
        // A script can exit immediately after the CLI acknowledges its callback.
        // Check the channel after sampling exit status so the callback wins.
        let status = child.try_wait();
        if let Ok(callback) = callback_rx.try_recv() {
            return match callback {
                LauncherCallback::Handled { editor_pid } => {
                    log::info!("Script signaled handled, editor_pid: {:?}", editor_pid);
                    LauncherResult::Handled(SpawnInfo {
                        terminal_type: TerminalType::Custom,
                        process_id: editor_pid,
                        child: None,
                        window_title: None,
                    })
                }
                LauncherCallback::Fallthrough => {
                    log::info!("Script signaled fallthrough");
                    LauncherResult::Fallthrough
                }
            };
        }

        if let Ok(Some(status)) = status {
            if !status.success() {
                return LauncherResult::Error(format!(
                    "Launcher script exited with code {}",
                    status.code().unwrap_or(-1)
                ));
            }

            // A terminal client can exit successfully before its new pane
            // sends launcher-handled. Only legacy hooks infer a fallback.
            if let Some(name) = legacy_process_name {
                if let Some(pid) = find_editor_pid_for_file_no_delay(file_path, name) {
                    return LauncherResult::Handled(SpawnInfo {
                        terminal_type: TerminalType::Custom,
                        process_id: Some(pid),
                        child: None,
                        window_title: None,
                    });
                }
                return LauncherResult::Fallthrough;
            }
        }

        // Check timeout
        if start.elapsed() > timeout {
            log::warn!("Launcher script timed out waiting for IPC callback");
            return LauncherResult::Error(
                "Launcher script timed out without sending callback".to_string(),
            );
        }

        std::thread::sleep(poll_interval);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn callback_after_exit(callback: LauncherCallback) -> LauncherResult {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut child = Command::new("/usr/bin/false").spawn().unwrap();
        tx.send(callback).unwrap();
        child.wait().unwrap();
        wait_for_callback_or_exit(rx, &mut child, "", None, Duration::ZERO)
    }

    #[test]
    fn detached_terminal_can_report_the_editor_after_the_client_exits() {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut child = Command::new("/usr/bin/true").spawn().unwrap();
        child.wait().unwrap();
        let sender = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(75));
            tx.send(LauncherCallback::Handled {
                editor_pid: Some(42),
            })
            .unwrap();
        });
        let result = wait_for_callback_or_exit(rx, &mut child, "", None, Duration::from_secs(2));
        sender.join().unwrap();
        assert_eq!(result.into_standalone().unwrap().process_id, Some(42));
    }

    #[test]
    fn handled_callback_keeps_the_reported_pid_after_script_exit() {
        let result = callback_after_exit(LauncherCallback::Handled {
            editor_pid: Some(42),
        });
        assert!(matches!(
            result.into_standalone(),
            Ok(SpawnInfo {
                terminal_type: TerminalType::Custom,
                process_id: Some(42),
                ..
            })
        ));
    }

    #[test]
    fn only_a_hook_can_fall_through_to_a_terminal() {
        let result = callback_after_exit(LauncherCallback::Fallthrough);
        assert!(matches!(result, LauncherResult::Fallthrough));
        assert!(matches!(result.into_standalone(), Err(e) if e.contains("No fallback")));
    }
}
