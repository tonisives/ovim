#!/bin/bash
# Pass the terminal command and its flags, for example: custom-terminal.sh alacritty -e
set -eu

if [ "$#" -eq 0 ]; then
    echo "Usage: custom-terminal.sh <terminal> [flags ...]" >&2
    exit 1
fi

export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:/Applications/Alacritty.app/Contents/MacOS"
editor=$(command -v "$OVIM_EDITOR")
if [ "${editor##*/}" = nvim ] && [ -n "$OVIM_SOCKET" ]; then
    args=(--listen "$OVIM_SOCKET" "$OVIM_FILE")
else
    args=("$OVIM_FILE")
fi

# Report the PID inside the terminal. exec keeps it when the editor starts.
exec "$@" /bin/sh -ec '
    "$1" launcher-handled --session "$2" --pid "$$"
    shift 2
    exec "$@"
' ovim "$OVIM_CLI" "$OVIM_SESSION_ID" "$editor" "${args[@]}"
