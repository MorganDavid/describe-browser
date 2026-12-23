#!/bin/sh
# Builds Describe.app and opens it. Logs appear here; Ctrl-C quits.
# Usage: ./run.sh [--release] [--config <folder>]
set -eu
started_in=$PWD
cd "$(dirname "$0")"

# Ghostty, which draws the terminals, is built with Zig the first time.
if ! command -v zig >/dev/null 2>&1 && [ -z "${ZIG-}" ]; then
    echo "Describe needs Zig 0.17 to build its terminals: brew install zig" >&2
    exit 1
fi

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
exec "$app/Contents/MacOS/describe-browser" "$@"
