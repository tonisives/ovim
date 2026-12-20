#!/bin/bash
# In Ovim’s Edit Popup settings, choose Neovim and Custom terminal.
# Click Edit Launcher Script and paste this script in place of the starter.
#
# In Rex, open Settings > Interface > Quick Terminal. Set Host to This Mac
# and enable Close when focus is lost. Leave Rex running with Quick Terminal hidden.
set -eu

export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"
rex=$(command -v rex || echo "/Applications/Rex.app/Contents/Helpers/Rex Server.rex/Contents/MacOS/rex")
editor=$(command -v "$OVIM_EDITOR")

if ! "$rex" do client.quick_terminal.toggle; then
    exec "$OVIM_CLI" launcher-fallthrough --session "$OVIM_SESSION_ID"
fi

# Rex creates the local session the first time Quick Terminal opens.
for ((i = 0; i < 30; i++)); do
    if "$rex" session inspect quick-terminal >/dev/null 2>&1; then
        # Zoom a fresh pane, leaving any running command in the original pane alone.
        # exec keeps the PID we report to Ovim when the shell becomes Neovim.
        exec "$rex" split -s quick-terminal --wait --shell=none -- /bin/sh -ec '
            rex zoom --on
            "$1" launcher-handled --session "$2" --pid "$$"
            exec "$3" --listen "$4" "$5"
        ' ovim "$OVIM_CLI" "$OVIM_SESSION_ID" "$editor" "$OVIM_SOCKET" "$OVIM_FILE"
    fi
    sleep 0.1
done

echo "No local Rex Quick Terminal session found" >&2
exit 1
