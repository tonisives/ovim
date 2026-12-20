//! Neovim RPC communication for live buffer sync
//!
//! This module connects to a running neovim instance via Unix socket
//! and subscribes to buffer change notifications to enable live text sync.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use nvim_rs::compat::tokio::Compat;
use nvim_rs::create::tokio::new_path;
use nvim_rs::rpc::handler::Handler;
use nvim_rs::{Neovim, Value, Window};
use tokio::io::WriteHalf;
use tokio::net::UnixStream;
use tokio::sync::Mutex;

/// Type alias for the neovim connection writer
type NvimWriter = Compat<WriteHalf<UnixStream>>;

/// Callback type for buffer line changes
/// Receives the full buffer content as a vector of lines
pub type OnLinesCallback = Arc<dyn Fn(Vec<String>) + Send + Sync>;

/// Handler for neovim RPC notifications
#[derive(Clone)]
pub struct BufferHandler {
    /// Callback invoked when buffer lines change
    on_lines: OnLinesCallback,
    /// Current buffer content (reconstructed from events)
    buffer_lines: Arc<Mutex<Vec<String>>>,
    /// Flag to track if live sync is working
    live_sync_active: Arc<Mutex<bool>>,
}

impl BufferHandler {
    /// Create a new buffer handler with the given callback
    pub fn new(on_lines: OnLinesCallback) -> Self {
        Self {
            on_lines,
            buffer_lines: Arc::new(Mutex::new(Vec::new())),
            live_sync_active: Arc::new(Mutex::new(false)),
        }
    }

    /// Check if live sync is active
    #[allow(dead_code)]
    pub async fn is_live_sync_active(&self) -> bool {
        *self.live_sync_active.lock().await
    }
}

#[async_trait]
impl Handler for BufferHandler {
    type Writer = NvimWriter;

    async fn handle_notify(&self, name: String, args: Vec<Value>, _neovim: Neovim<Self::Writer>) {
        match name.as_str() {
            "nvim_buf_lines_event" => {
                // Event args: [buf, changedtick, firstline, lastline, linedata, more]
                if args.len() >= 5 {
                    let firstline = args[2].as_i64().unwrap_or(0) as usize;
                    let lastline = args[3].as_i64().unwrap_or(0) as usize;
                    let linedata = &args[4];

                    // Extract new lines from the event
                    // Note: Empty lines come as empty strings "", not null/nil
                    // We use map instead of filter_map to preserve all lines including empty ones
                    let new_lines: Vec<String> = if let Value::Array(arr) = linedata {
                        arr.iter()
                            .map(|v| v.as_str().unwrap_or("").to_string())
                            .collect()
                    } else {
                        Vec::new()
                    };

                    // Update our buffer state
                    let mut buffer = self.buffer_lines.lock().await;

                    // Handle the line replacement
                    if firstline <= buffer.len() {
                        // Remove old lines in the range
                        let end = lastline.min(buffer.len());
                        if firstline < end {
                            buffer.drain(firstline..end);
                        }
                        // Insert new lines
                        for (i, line) in new_lines.into_iter().enumerate() {
                            if firstline + i <= buffer.len() {
                                buffer.insert(firstline + i, line);
                            } else {
                                buffer.push(line);
                            }
                        }
                    } else {
                        // Append to buffer
                        buffer.extend(new_lines);
                    }

                    // Mark live sync as active
                    *self.live_sync_active.lock().await = true;

                    // Call the callback with the full buffer
                    let full_content = buffer.clone();
                    drop(buffer);
                    (self.on_lines)(full_content);
                }
            }
            "nvim_buf_changedtick_event" => {
                // Buffer changed but no line data - ignore
                log::debug!("Buffer changedtick event received");
            }
            "nvim_buf_detach_event" => {
                log::info!("Buffer detach event received");
                *self.live_sync_active.lock().await = false;
            }
            _ => {
                log::debug!("Unhandled notification: {}", name);
            }
        }
    }

    async fn handle_request(
        &self,
        name: String,
        _args: Vec<Value>,
        _neovim: Neovim<Self::Writer>,
    ) -> Result<Value, Value> {
        log::debug!("Unhandled request: {}", name);
        Err(Value::from(format!("Unknown request: {}", name)))
    }
}

/// Active RPC session with neovim
pub struct NvimRpcSession {
    neovim: Neovim<NvimWriter>,
    pub process_id: u32,
    reader: tokio::task::JoinHandle<()>,
}

impl NvimRpcSession {
    pub fn is_connected(&self) -> bool {
        !self.reader.is_finished()
    }

    pub async fn attach(&self, edit_file: &Path) -> Result<(), String> {
        tokio::time::timeout(
            Duration::from_secs(5),
            attach_edit_buffer(&self.neovim, edit_file),
        )
        .await
        .map_err(|_| "Timed out waiting for Neovim to load the edit file".to_string())?
    }

    // Window 0 is resolved by Neovim in the same request as the cursor
    // operation. A split can disappear between two separate requests.
    fn current_window(&self) -> Window<NvimWriter> {
        Window::new(Value::from(0), self.neovim.clone())
    }

    /// Set cursor position in nvim (1-based line and column)
    pub async fn set_cursor(&self, line: usize, column: usize) -> Result<(), String> {
        // nvim uses 1-based line numbers and 0-based column
        let nvim_line = (line + 1) as i64;
        let nvim_col = column as i64;

        self.current_window()
            .set_cursor((nvim_line, nvim_col))
            .await
            .map_err(|e| format!("Failed to set cursor: {}", e))?;

        Ok(())
    }

    /// Get cursor position from nvim (returns 0-based line and column)
    pub async fn get_cursor(&self) -> Result<(usize, usize), String> {
        let (line, col) = self
            .current_window()
            .get_cursor()
            .await
            .map_err(|e| format!("Failed to get cursor: {}", e))?;

        // Convert from nvim's 1-based line to 0-based
        Ok(((line - 1) as usize, col as usize))
    }

    /// Get the current filetype from nvim
    pub async fn get_filetype(&self) -> Result<String, String> {
        let opts = vec![(Value::from("scope"), Value::from("local"))];
        let value = self
            .neovim
            .get_option_value("filetype", opts)
            .await
            .map_err(|e| format!("Failed to get filetype: {}", e))?;

        value
            .as_str()
            .map(|s| s.to_string())
            .ok_or_else(|| "Filetype is not a string".to_string())
    }
}

/// Connect to a running neovim instance via Unix socket
///
/// Retries connection with exponential backoff since nvim takes time to start.
/// The socket can accept connections before the edit file has been loaded.
pub async fn connect_to_nvim(
    socket_path: &Path,
    on_lines: OnLinesCallback,
) -> Result<NvimRpcSession, String> {
    let handler = BufferHandler::new(on_lines);

    // Retry with exponential backoff
    let mut delay = Duration::from_millis(100);
    let max_delay = Duration::from_secs(5);
    let mut total_waited = Duration::ZERO;

    let (neovim, io_handler) = loop {
        match new_path(socket_path, handler.clone()).await {
            Ok(result) => break result,
            Err(e) => {
                if total_waited >= max_delay {
                    return Err(format!(
                        "Failed to connect to nvim socket after {:?}: {}",
                        total_waited, e
                    ));
                }
                log::debug!(
                    "Waiting for nvim socket ({}ms elapsed): {}",
                    total_waited.as_millis(),
                    e
                );
                tokio::time::sleep(delay).await;
                total_waited += delay;
                delay = (delay * 2).min(Duration::from_secs(1));
            }
        }
    };

    // Spawn the IO handler in background
    let reader = tokio::spawn(async move {
        match io_handler.await {
            Ok(Ok(())) => log::debug!("Neovim IO handler finished normally"),
            Ok(Err(e)) => {
                // Log at debug level since disconnect is expected when nvim exits
                log::debug!("Neovim IO handler finished with error: {:?}", e);
            }
            Err(e) => {
                log::debug!("Neovim IO handler task failed: {:?}", e);
            }
        }
    });

    log::info!("Connected to nvim at {:?}", socket_path);

    // Ask the server on this session's socket. A terminal or launcher
    // process can have a different lifetime from the editor.
    let pid = tokio::time::timeout(max_delay, neovim.call_function("getpid", vec![]))
        .await
        .map_err(|_| "Timed out reading the Neovim PID".to_string())?
        .map_err(|e| format!("Failed to read the Neovim PID: {e}"))?;
    let process_id = pid
        .as_i64()
        .filter(|pid| (1..=i32::MAX as i64).contains(pid))
        .ok_or("Invalid Neovim PID")? as u32;

    Ok(NvimRpcSession {
        neovim,
        process_id,
        reader,
    })
}

async fn attach_edit_buffer(neovim: &Neovim<NvimWriter>, edit_file: &Path) -> Result<(), String> {
    // Neovim resolves symlinks, including macOS /var -> /private/var.
    let resolved = edit_file
        .canonicalize()
        .map_err(|e| format!("Failed to resolve edit file: {e}"))?;
    loop {
        let entered = neovim
            .get_vvar("vim_did_enter")
            .await
            .map_err(|e| format!("Failed to check Neovim startup: {e}"))?;
        if entered.as_i64() == Some(1) {
            let buffer = neovim
                .get_current_buf()
                .await
                .map_err(|e| format!("Failed to get current buffer: {e}"))?;
            let name = buffer
                .get_name()
                .await
                .map_err(|e| format!("Failed to get buffer name: {e}"))?;
            // send_buffer=true delivers the initial contents and subsequent
            // edits in order, without a gap between reading and subscribing.
            if (Path::new(&name) == edit_file || Path::new(&name) == resolved)
                && buffer
                    .attach(true, vec![])
                    .await
                    .map_err(|e| format!("Failed to attach to buffer: {e}"))?
            {
                return Ok(());
            }
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn slow_startup_and_disconnect_keep_the_edit_until_neovim_exits() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().simple().to_string());
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("edit test.txt");
        let socket = dir.join("n.sock");
        std::fs::write(&file, "test").unwrap();

        // Process RPC requests during startup, before the file is loaded.
        let child = Command::new("nvim")
            .args(["--clean", "--headless", "-n", "-i", "NONE", "--listen"])
            .arg(&socket)
            .args(["--cmd", "lua vim.wait(500)"])
            .arg(&file)
            .stdin(Stdio::null())
            .spawn();
        if matches!(&child, Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
            std::fs::remove_dir_all(&dir).unwrap();
            return;
        }
        let mut child = child.unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let first = rt.block_on(async {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let callback = Arc::new(move |lines| {
                let _ = tx.send(lines);
            });
            let session = connect_to_nvim(&socket, callback).await?;
            assert_eq!(session.process_id, child.id());
            session.attach(&file).await?;
            let first = tokio::time::timeout(Duration::from_secs(2), rx.recv())
                .await
                .map_err(|e| e.to_string())?;
            session
                .neovim
                .command("split | close")
                .await
                .map_err(|e| e.to_string())?;
            session.set_cursor(0, 1).await?;
            assert_eq!(session.get_cursor().await?, (0, 1));

            // Close the listening socket and the RPC channel, then save later.
            session
                .neovim
                .command(concat!(
                    "lua vim.defer_fn(function() vim.fn.serverstop(vim.v.servername); ",
                    "for _, c in ipairs(vim.api.nvim_list_chans()) do ",
                    "if c.mode == 'rpc' then vim.fn.chanclose(c.id) end end end, 50); ",
                    "vim.defer_fn(function() vim.api.nvim_set_current_line('saved'); ",
                    "vim.cmd('wq') end, 450)"
                ))
                .await
                .map_err(|e| e.to_string())?;

            let track = async {
                super::super::track_editor(&session, None).await;
                std::fs::read_to_string(&file).unwrap()
            };
            // The terminal normally reaps Neovim.
            let reap = async {
                while child.try_wait().unwrap().is_none() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            };
            let (saved, ()) =
                tokio::time::timeout(Duration::from_secs(3), async { tokio::join!(track, reap) })
                    .await
                    .map_err(|e| e.to_string())?;
            assert_eq!(saved, "saved\n");
            Ok::<_, String>(first)
        });
        let _ = child.kill();
        child.wait().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(first.unwrap(), Some(vec!["test".to_string()]));
    }
}
