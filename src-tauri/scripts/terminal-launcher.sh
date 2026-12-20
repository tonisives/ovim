#!/bin/bash
# Edit Popup runs this script when you choose Custom terminal or enable
# "Use custom launcher script" for a built-in terminal.

if [ "$OVIM_TERMINAL" = custom ]; then
    # Replace alacritty -e with your terminal command and flags.
    exec "$HOME/Library/Application Support/ovim/samples/custom-terminal.sh" alacritty -e
fi

# Let Ovim open the selected built-in terminal.
exec "$OVIM_CLI" launcher-fallthrough --session "$OVIM_SESSION_ID"
