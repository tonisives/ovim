#!/bin/bash
# Install takoctl and make sure it's on your PATH. Keep Tako running.
set -eu

export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"
exec "$HOME/Library/Application Support/ovim/samples/custom-terminal.sh" takoctl run --
