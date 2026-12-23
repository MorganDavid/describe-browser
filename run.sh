#!/bin/sh
# Builds change-browse.app and opens it. Logs appear here; Ctrl-C quits.
# Usage: ./run.sh [--release] [--config <folder>]
set -eu
started_in=$PWD
cd "$(dirname "$0")"

profile=debug
if [ "${1-}" = --release ]; then
    profile=release
    shift
    cargo build --locked --release
else
    cargo build --locked
fi

app=$(./make-app.sh "$profile")
codesign --force --sign - "$app"

# So that --config can be relative to where you are.
cd "$started_in"
exec "$app/Contents/MacOS/change-browse" "$@"
