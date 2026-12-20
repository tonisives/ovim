//! Process management utilities for terminal spawning

use std::process::Command;
use std::thread;
use std::time::Duration;

/// Find the editor process editing a specific file (with initial delay)
pub fn find_editor_pid_for_file(file_path: &str, process_name: &str) -> Option<u32> {
    // Small delay to let editor start
    thread::sleep(Duration::from_millis(500));
    find_editor_pid_for_file_no_delay(file_path, process_name)
}

/// Find the editor process editing a specific file (no delay, for polling)
pub fn find_editor_pid_for_file_no_delay(file_path: &str, process_name: &str) -> Option<u32> {
    if process_name.is_empty() || file_path.is_empty() {
        return None;
    }

    // Neovim normally closes the file descriptor after loading the file.
    // Only accept an editor whose arguments include this session's file.
    let editors = Command::new("pgrep")
        .args(["-x", process_name])
        .output()
        .ok()?;
    if !editors.status.success() {
        return None;
    }
    let pids = String::from_utf8(editors.stdout).ok()?.replace('\n', ",");
    let output = Command::new("ps")
        .args(["-ww", "-p", pids.trim_end_matches(','), "-o", "pid=,args="])
        .output()
        .ok()?;
    editor_pid_for_args(&String::from_utf8_lossy(&output.stdout), file_path)
}

fn editor_pid_for_args(processes: &str, file_path: &str) -> Option<u32> {
    processes.lines().find_map(|line| {
        let (pid, args) = line.trim_start().split_once(' ')?;
        let (before, after) = args.split_once(file_path)?;
        if before.ends_with(' ') && (after.is_empty() || after.starts_with(' ')) {
            pid.parse().ok()
        } else {
            None
        }
    })
}

/// Common installation paths to check for binaries on macOS
/// These are checked when the app is launched from GUI and has limited PATH
const COMMON_BIN_PATHS: &[&str] = &[
    "/opt/homebrew/bin",      // Apple Silicon Homebrew
    "/usr/local/bin",         // Intel Homebrew / manual installs
    "/usr/bin",               // System binaries
    "/bin",                   // Core system binaries
];

/// Common application bundle paths for terminal emulators on macOS
const TERMINAL_APP_PATHS: &[(&str, &str)] = &[
    ("alacritty", "/Applications/Alacritty.app/Contents/MacOS/alacritty"),
    ("kitty", "/Applications/kitty.app/Contents/MacOS/kitty"),
    ("wezterm", "/Applications/WezTerm.app/Contents/MacOS/wezterm"),
    ("ghostty", "/Applications/Ghostty.app/Contents/MacOS/ghostty"),
];

/// Resolve a command name to its absolute path
/// Checks common installation locations for GUI launches with limited PATH
pub fn resolve_command_path(cmd: &str) -> String {
    // If already absolute path, return as-is
    if cmd.starts_with('/') {
        return cmd.to_string();
    }

    // Check common binary paths first (for GUI launches with minimal PATH)
    for base in COMMON_BIN_PATHS {
        let full_path = format!("{}/{}", base, cmd);
        if std::path::Path::new(&full_path).exists() {
            log::info!("Found {} at {}", cmd, full_path);
            return full_path;
        }
    }

    // Try to resolve using `which` (works if PATH is set correctly)
    if let Ok(output) = Command::new("which").arg(cmd).output() {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path.is_empty() {
                return path;
            }
        }
    }

    // Fallback: return original (might work if PATH is set)
    cmd.to_string()
}

/// Resolve a terminal command to its absolute path
/// First checks common macOS application bundle locations, then falls back to resolve_command_path
pub fn resolve_terminal_path(terminal_name: &str) -> String {
    // If it's a .app bundle path, extract the binary from inside
    if terminal_name.ends_with(".app") {
        // Get the app name without .app extension
        let app_name = std::path::Path::new(terminal_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");

        // Try to find the binary inside Contents/MacOS
        let binary_path = format!("{}/Contents/MacOS/{}", terminal_name, app_name);
        if std::path::Path::new(&binary_path).exists() {
            log::info!("Resolved .app bundle {} to binary {}", terminal_name, binary_path);
            return binary_path;
        }

        // Some apps have lowercase binary names
        let lowercase_binary = format!("{}/Contents/MacOS/{}", terminal_name, app_name.to_lowercase());
        if std::path::Path::new(&lowercase_binary).exists() {
            log::info!("Resolved .app bundle {} to binary {}", terminal_name, lowercase_binary);
            return lowercase_binary;
        }

        log::warn!("Could not find binary in .app bundle: {}", terminal_name);
    }

    // Check for known terminal app bundle paths
    let lowercase = terminal_name.to_lowercase();
    for (name, app_path) in TERMINAL_APP_PATHS {
        if lowercase == *name && std::path::Path::new(app_path).exists() {
            log::info!("Found {} at {}", terminal_name, app_path);
            return app_path.to_string();
        }
    }

    // Fall back to general command resolution
    resolve_command_path(terminal_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_uses_another_editor_when_the_popup_exits_quickly() {
        let processes = " 121 /bin/nvim /tmp/edit 1.txt.bak\n 122 /bin/nvim /tmp/edit 2.txt";
        assert_eq!(editor_pid_for_args(processes, "/tmp/edit 1.txt"), None);
        assert_eq!(editor_pid_for_args(processes, "/tmp/edit 2.txt"), Some(122));
    }
}
