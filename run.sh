#!/bin/sh
# Builds change-browse.app and opens it. Logs appear here; Ctrl-C quits.
# Usage: ./run.sh [--release] [--config <folder>]
set -eu
started_in=$PWD
cd "$(dirname "$0")"
project=$PWD

profile=debug
if [ "${1-}" = --release ]; then
    profile=release
    shift
    cargo build --locked --release
else
    cargo build --locked
fi

app="$project/target/$profile/change-browse.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp macos/Info.plist "$app/Contents/Info.plist"
cp macos/change-browse.icns "$app/Contents/Resources/change-browse.icns"
cp "target/$profile/change-browse" "$app/Contents/MacOS/change-browse"
cp -R mods "$app/Contents/Resources/mods"
if ad_blocker=$(./get-ublock-origin-lite.sh); then
    cp -R "$ad_blocker" "$app/Contents/Resources/mods/ublock-origin-lite"
else
    echo "could not get uBlock Origin Lite, so this browser doesn't block ads" >&2
fi
cp -R templates "$app/Contents/Resources/templates"
cp shortcuts.json "$app/Contents/Resources/shortcuts.json"
cp -R themes "$app/Contents/Resources/themes"
# Of the icons and the font, which are inside the program, and of the ad blocker.
cp -R licenses "$app/Contents/Resources/licenses"
# For `change-browse check`. Everything else works without it.
if typescript=$(./get-typescript.sh); then
    cp -R "$typescript" "$app/Contents/Resources/typescript"
else
    echo "could not get TypeScript, so \`change-browse check\` can't check types" >&2
fi
codesign --force --sign - "$app"

# So that --config can be relative to where you are.
cd "$started_in"
exec "$app/Contents/MacOS/change-browse" "$@"
