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

if ! pgrep -x Rex >/dev/null; then
    open -g -b com.superlogical.rex || fail "Open Rex and try again."
fi

# Rex only offers a toggle. The session stays attached even when hidden.
quick_terminal_visible() {
    [[ $(osascript -l JavaScript <<'JXA'
ObjC.import("CoreGraphics")
const windows = ObjC.castRefToObject($.CGWindowListCopyWindowInfo(1, 0))
ObjC.deepUnwrap(windows).some(w => w.kCGWindowOwnerName === "Rex" &&
    w.kCGWindowLayer === 3 && w.kCGWindowAlpha > 0 &&
    (!w.kCGWindowName || /quick[- ]terminal/i.test(w.kCGWindowName)))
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
    while ! error=$("$rex" --timeout 2s do client.quick_terminal.toggle 2>&1); do
        [[ "$error" == *"no app client is connected"* && $SECONDS -lt 4 ]] || fail "$error"
        sleep 0.1
    done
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

# Rex acknowledges zoom before it resizes the new pane. Wait for the original
# dimensions so Neovim draws its first frame at full size.
"$rex" split -s quick-terminal --wait --shell=none -- /bin/sh -ec '
    "$6" zoom --on
    for i in 1 2 3 4 5 6 7 8 9 10; do
        [ "$(stty size)" = "$7 $8" ] && break
        sleep 0.03
    done
    # Some clients send the first resize only on keyboard input.
    [ "$(stty size)" != "24 80" ] || stty rows "$7" cols "$8"
    "$1" launcher-handled --session "$2" --pid "$$"
    exec "$3" --listen "$4" "$5"
' ovim "$OVIM_CLI" "$OVIM_SESSION_ID" "$editor" "$OVIM_SOCKET" "$OVIM_FILE" "$rex" "$rows" "$cols"
