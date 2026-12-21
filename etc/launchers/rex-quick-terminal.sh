#!/bin/bash
# In Ovim’s Edit Popup settings, choose Neovim and Custom terminal.
#
# In Rex Settings > General > Client Info, enable Remote Control.
# Under Interface > Quick Terminal, set Host to This Mac.
set -eu

fail() {
    if [[ "$OVIM_TERMINAL" != custom ]]; then
        exec "$OVIM_CLI" launcher-fallthrough --session "$OVIM_SESSION_ID"
    fi
    # Show the reason without keeping Ovim waiting for a callback.
    osascript - "$1" <<'APPLESCRIPT' &
on run argv
    display alert "Ovim couldn’t open Rex Quick Terminal" message (item 1 of argv)
end run
APPLESCRIPT
    exit 1
}

export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"
rex=$(command -v rex || echo "/Applications/Rex.app/Contents/Helpers/Rex Server.rex/Contents/MacOS/rex")
[[ -x "$rex" ]] || fail "Install Rex in Applications or add its CLI to PATH."
editor=$(command -v "$OVIM_EDITOR") || fail "Couldn’t find $OVIM_EDITOR."

# Rex only offers a toggle. The session stays attached even when hidden.
quick_terminal_visible() {
    [[ $(osascript -l JavaScript - "${1:-0}" <<'JXA'
ObjC.import("CoreGraphics")
function run([retries]) {
    for (;;) {
        const windows = ObjC.castRefToObject($.CGWindowListCopyWindowInfo(1, 0))
        if (ObjC.deepUnwrap(windows).some(w => w.kCGWindowOwnerName === "Rex" &&
            w.kCGWindowLayer === 3 && w.kCGWindowAlpha > 0 &&
            (!w.kCGWindowName || /quick[- ]terminal/i.test(w.kCGWindowName)))) return true
        if (retries-- <= 0) return false
        delay(0.05)
    }
}
JXA
    ) == true ]]
}

hide_popup() {
    # Let Rex hide on focus loss first. Never toggle a hidden window back on.
    sleep 0.2
    if quick_terminal_visible; then
        "$rex" do client.quick_terminal.toggle
    fi
}

if ! quick_terminal_visible; then
    # Rex can be running in the background with its last workspace closed.
    opened=false
    while ! error=$("$rex" --timeout 2s do client.quick_terminal.toggle 2>&1); do
        case "$error" in
            *"no app client is connected"*|*"no window to act in"*) ;;
            *) fail "$error" ;;
        esac
        if [[ $opened == false ]]; then
            open -g -b com.superlogical.rex || fail "Open Rex and try again."
            opened=true
        fi
        (( SECONDS < 4 )) || fail "Open a Rex workspace window and try again."
        sleep 0.1
    done
    quick_terminal_visible 30 || fail "Quick Terminal didn’t appear. Open it in Rex and try again."
    trap hide_popup EXIT
fi

# Rex creates the local session the first time Quick Terminal opens.
for ((i = 0; i < 30; i++)); do
    size=$("$rex" do -s quick-terminal com.superlogical.terminal.size --json 2>/dev/null) && break
    sleep 0.1
done
[[ -n "$size" ]] || fail "In Rex Settings > Interface > Quick Terminal, set Host to This Mac."
rows=$(plutil -extract rows raw -o - - <<< "$size")
cols=$(plutil -extract columns raw -o - - <<< "$size")

# A floating layer fills Quick Terminal without splitting the workspace.
block=$("$rex" do -s quick-terminal - "cli=$OVIM_CLI" "session=$OVIM_SESSION_ID" \
    "editor=$editor" "socket=$OVIM_SOCKET" "file=$OVIM_FILE" "rows=$rows" "cols=$cols" <<'LUA'
local label = "Ovim Edit Popup"
for _, b in ipairs(rex.session.list_blocks().blocks) do
    if b.label == label and b.placement == "placed" then
        rex.session.focus_block{block_id = b.block_id}
        print("resumed")
        return
    end
end

local a = rex.args
local layer = rex.session.new_layer{
    bounds = {0, 0, 1, 1}, focus = true,
    layout = rex.layout.block{
        flavor = "com.superlogical.terminal.shell", label = label,
        options = {
            shell = "none", size = {rows = a.rows, columns = a.cols},
            exit = {on_completion = true, quick_exit_threshold_ms = 0},
            command = {"/bin/sh", "-ec", [[
                "$1" launcher-handled --session "$2" --pid "$$"
                exec "$3" --listen "$4" "$5"
            ]], "ovim", a.cli, a.session, a.editor, a.socket, a.file}
        }
    }
}
print(layer.block_ids[1])
LUA
) || fail "Rex couldn’t open the editor pane."

if [[ $block == resumed ]]; then
    # The original launcher still tracks this editor and its text field.
    trap - EXIT
    exit 1
fi
"$rex" wait "$block"
