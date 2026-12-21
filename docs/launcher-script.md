# Edit Popup launcher scripts

In **Settings > Edit Popup > Config**, choose how Ovim starts the editor.

- For a script that always opens the editor, set **Terminal** to **Custom terminal**. Ovim runs it once. If the script requests a fallback, the popup stops.
- For a script with a fallback, select a terminal and check **Use custom launcher script**. The script can ask Ovim to open that terminal.

By default, **Edit Launcher Script** opens `~/Library/Application Support/ovim/terminal-launcher.sh`. The [starter script](#custom-terminal) uses Alacritty as an example. With **Custom terminal** selected, Ovim opens the active script in your Mac’s text editor.

## Environment Variables

| Variable          | Description                                 |
| ----------------- | ------------------------------------------- |
| `OVIM_CLI`        | Path to the Ovim CLI                        |
| `OVIM_FILE`       | Path to the temp file to edit               |
| `OVIM_EDITOR`     | Configured editor executable (e.g., `nvim`) |
| `OVIM_SOCKET`     | RPC socket path for live sync               |
| `OVIM_SESSION_ID` | Unique session ID for IPC callbacks         |
| `OVIM_TERMINAL`   | Selected terminal or `custom`               |
| `OVIM_WIDTH`      | Popup width in pixels                       |
| `OVIM_HEIGHT`     | Popup height in pixels                      |
| `OVIM_X`          | Popup X position                            |
| `OVIM_Y`          | Popup Y position                            |

## Callbacks

Send one callback within 10 seconds. If your script starts the editor, pass its PID so Ovim can track it even when live sync is off.

```bash
"$OVIM_CLI" launcher-handled --session "$OVIM_SESSION_ID" --pid "$editor_pid"
```

To use the selected fallback terminal, call this instead.

```bash
exec "$OVIM_CLI" launcher-fallthrough --session "$OVIM_SESSION_ID"
```

## Examples

Ovim copies [bundled examples](../src-tauri/scripts/samples) to `~/Library/Application Support/ovim/samples/` on startup and leaves existing files alone.

### Custom terminal

Choosing **Custom terminal** opens **Community scripts**. Ovim loads the [list](../etc/launchers/launchers.json) from GitHub. Click **Preview** to read the setup notes and script, then **Use script** to save and select a local copy. Ovim runs it the next time you open Edit Popup.

- [Rex Quick Terminal](../etc/launchers/rex-quick-terminal.sh) opens Neovim over your shell. In [Rex Settings](https://www.superlogical.com/rex/docs/reference/mac-settings), enable **General > Client Info > Remote Control** and set **Interface > Quick Terminal > Host** to **This Mac**. If all workspace windows are closed, Ovim reopens one so Rex can show Quick Terminal. Hiding the popup keeps your edit running. Use the shortcut again to resume it, then `ZZ` to save or `:q!` to discard.
- [Tako](../etc/launchers/tako.sh) uses `takoctl run --` to start the editor.

Installed scripts work offline. To update one, open **Community scripts** again and preview the latest version. If the contents differ, Ovim saves a numbered copy and keeps your edits. Use **Launcher script** to switch between copies or return to `terminal-launcher.sh`.

#### Write your own

Close the picker, select `terminal-launcher.sh` and click **Edit Launcher Script**. On a new install, replace `alacritty -e` with your terminal command and flags. If you have Alacritty, you can test the script as written.

If you already have a launcher, add this block below the shebang, before any fallback.

```bash
if [ "$OVIM_TERMINAL" = custom ]; then
    exec "$HOME/Library/Application Support/ovim/samples/custom-terminal.sh" alacritty -e
fi
```

The [sample](../src-tauri/scripts/samples/custom-terminal.sh) works with terminals that accept a command and arguments. It reports the editor’s process ID to Ovim and starts Neovim with a live sync socket.

Trigger Edit Popup from a text field. Use `:wq` to save or `:q!` to discard changes.

#### Share a script

Open a pull request with your `.sh` file in [etc/launchers](../etc/launchers) and an entry in [launchers.json](../etc/launchers/launchers.json). Use lowercase letters, digits, hyphens or underscores for the filename before `.sh`. Include setup notes in comments at the top of the script. Add your GitHub username as `maintainer` if you’ll maintain it.

Test saving and discarding from a text field. Once the PR merges, the script appears in the picker without an Ovim release.

### Tmux Popup

Run Neovim in a tmux popup.

```bash
#!/bin/bash

# Check if tmux is available and has a session
if command -v tmux &>/dev/null && tmux list-sessions &>/dev/null 2>&1; then
    # Focus the terminal running tmux
    osascript -e 'tell application "Alacritty" to activate'

    # Signal we're handling it
    "$OVIM_CLI" launcher-handled --session "$OVIM_SESSION_ID"

    # Open editor in tmux popup (blocks until closed)
    exec tmux popup -E -w 80% -h 80% "$OVIM_EDITOR --listen $OVIM_SOCKET $OVIM_FILE"

fi

# No tmux - fall through to normal terminal
"$OVIM_CLI" launcher-fallthrough --session "$OVIM_SESSION_ID"
```

### Tmux Split Pane

Open Neovim in a new pane.

```bash
#!/bin/bash

if command -v tmux &>/dev/null && tmux list-sessions &>/dev/null 2>&1; then
    osascript -e 'tell application "Alacritty" to activate'

    # Create a new pane and get its ID
    PANE_ID=$(tmux split-window -h -P -F '#{pane_id}' \
        "$OVIM_EDITOR --listen $OVIM_SOCKET $OVIM_FILE")

    # Get the PID of the process in that pane
    EDITOR_PID=$(tmux display-message -p -t "$PANE_ID" '#{pane_pid}')

    "$OVIM_CLI" launcher-handled --session "$OVIM_SESSION_ID" --pid "$EDITOR_PID"

    # Wait for pane to close
    while tmux list-panes -F '#{pane_id}' | grep -q "$PANE_ID"; do
        sleep 0.5
    done
    exit 0
fi

"$OVIM_CLI" launcher-fallthrough --session "$OVIM_SESSION_ID"
```

### Send to Existing Neovim (via nvr)

Use neovim-remote to open the file in an existing Neovim instance.

```bash
#!/bin/bash

# Check for existing nvim with a server
NVIM_SOCKET="/tmp/nvim-main.sock"

if [ -S "$NVIM_SOCKET" ]; then
    # Focus the terminal
    osascript -e 'tell application "Alacritty" to activate'

    # Open file in existing nvim
    nvr --servername "$NVIM_SOCKET" --remote "$OVIM_FILE"

    # Get nvim's PID
    NVIM_PID=$(lsof -t "$NVIM_SOCKET" 2>/dev/null | head -1)

    "$OVIM_CLI" launcher-handled --session "$OVIM_SESSION_ID" --pid "$NVIM_PID"

    # Wait for file to be closed in nvim
    while lsof "$OVIM_FILE" &>/dev/null; do
        sleep 0.5
    done
    exit 0
fi

"$OVIM_CLI" launcher-fallthrough --session "$OVIM_SESSION_ID"
```

### Conditional Terminal Selection

Use tmux when Alacritty is running and fall back to the selected terminal otherwise.

```bash
#!/bin/bash

# Check which apps are running
if pgrep -x "Alacritty" >/dev/null; then
    # Alacritty is running - use tmux popup
    if tmux list-sessions &>/dev/null 2>&1; then
        osascript -e 'tell application "Alacritty" to activate'
        "$OVIM_CLI" launcher-handled --session "$OVIM_SESSION_ID"
        exec tmux popup -E -w 80% -h 80% "$OVIM_EDITOR --listen $OVIM_SOCKET $OVIM_FILE"
    fi
fi

# Fall through to whatever terminal is configured
"$OVIM_CLI" launcher-fallthrough --session "$OVIM_SESSION_ID"
```

## Architecture

```mermaid
sequenceDiagram
    participant App as ovim App
    participant Script as Launcher Script
    participant CLI as ovim CLI
    participant IPC as IPC Socket
    participant Editor as Editor (nvim)

    App->>Script: spawn with env vars

    alt Script handles spawning
        Script->>CLI: ovim launcher-handled --session ID
        CLI->>IPC: LauncherHandled { session_id, pid }
        IPC->>App: Callback received
        Script->>Editor: spawn editor
        App->>Editor: Connect RPC for live sync
        Editor-->>App: Buffer changes
        Editor->>Editor: User edits & saves
        Editor->>Script: Exit
    else Script falls through to a configured terminal
        Script->>CLI: ovim launcher-fallthrough --session ID
        CLI->>IPC: LauncherFallthrough { session_id }
        IPC->>App: Callback received
        App->>App: Spawn configured terminal
        App->>Editor: Editor in terminal
    else Script falls through without a terminal
        App->>App: Stop the edit
    end
```

## Troubleshooting

### Script not running

- Select **Custom terminal** or enable **Use custom launcher script** for a built-in terminal.
- Make the script executable with `chmod +x "$HOME/Library/Application Support/ovim/terminal-launcher.sh"`

### Editor doesn't open

- Check the Ovim log with `tail -f /tmp/ovim-rust.log`

### Live sync not working

- Ensure you're passing `--listen $OVIM_SOCKET` to the editor
- Check that the RPC socket is being created

### Fallthrough not working

- Choose a built-in terminal and check **Use custom launcher script**. Pass `"$OVIM_SESSION_ID"` to `launcher-fallthrough`.

## File Locations

| File                                                      | Purpose                          |
| --------------------------------------------------------- | -------------------------------- |
| `~/Library/Application Support/ovim/terminal-launcher.sh` | Your launcher script             |
| `~/Library/Application Support/ovim/launchers/`           | Installed community scripts      |
| `~/Library/Application Support/ovim/samples/`             | Sample scripts for reference     |
| `~/Library/Caches/ovim.sock`                              | IPC socket for CLI communication |
| `~/Library/Caches/ovim/nvim_*.sock`                       | Per-session RPC sockets          |
