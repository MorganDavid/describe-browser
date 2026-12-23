#!/bin/sh
# Builds change-browse.app and opens it. Logs appear here; Ctrl-C quits.
# Usage: ./run.sh [--release]
set -eu
cd "$(dirname "$0")"

case "${1-}" in
    "") profile=debug ;;
    --release) profile=release ;;
    *) echo "usage: ./run.sh [--release]" >&2; exit 2 ;;
esac

cargo build --locked "$@"

app="target/$profile/change-browse.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp macos/Info.plist "$app/Contents/Info.plist"
cp "target/$profile/change-browse" "$app/Contents/MacOS/change-browse"
codesign --force --sign - "$app"

exec "$app/Contents/MacOS/change-browse"
