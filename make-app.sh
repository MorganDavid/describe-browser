#!/bin/sh
# Makes target/<profile>/Describe.app from a program that cargo has built, and prints
# where it is. run.sh and release.sh both use it, so a release is the app you try.
# It doesn't sign the app: run.sh signs it ad hoc, release.sh with your Developer ID.
#
# Usage: ./make-app.sh debug|release [--stop-if-anything-is-missing]
#
# Without the ad blocker or TypeScript, which are downloaded the first time, it carries on
# and says so, which is right while developing. A release must have both, so release.sh
# passes --stop-if-anything-is-missing.
set -eu
cd "$(dirname "$0")"
project=$PWD

profile=${1-}
case "$profile" in
debug | release) ;;
*)
    echo "usage: ./make-app.sh debug|release [--stop-if-anything-is-missing]" >&2
    exit 2
    ;;
esac
stop_if_anything_is_missing=false
if [ "${2-}" = --stop-if-anything-is-missing ]; then
    stop_if_anything_is_missing=true
fi

say_what_is_missing() {
    if [ "$stop_if_anything_is_missing" = true ]; then
        echo "stopped: $1" >&2
        exit 1
    fi
    echo "$1" >&2
}

app="$project/target/$profile/Describe.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp macos/Info.plist "$app/Contents/Info.plist"
# Cargo.toml owns the version.
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" \
    -c "Set :CFBundleVersion $version" "$app/Contents/Info.plist"
cp macos/describe-browser.icns "$app/Contents/Resources/describe-browser.icns"
cp "target/$profile/describe-browser" "$app/Contents/MacOS/describe-browser"
cp -R mods "$app/Contents/Resources/mods"
if ad_blocker=$(./get-ublock-origin-lite.sh); then
    cp -R "$ad_blocker" "$app/Contents/Resources/mods/ublock-origin-lite"
else
    say_what_is_missing "could not get uBlock Origin Lite, so this browser doesn't block ads"
fi
cp -R templates "$app/Contents/Resources/templates"
# Only for agents, who read them in `reference/`.
cp -R example-mods "$app/Contents/Resources/example-mods"
cp shortcuts.json "$app/Contents/Resources/shortcuts.json"
cp -R themes "$app/Contents/Resources/themes"
# Of the icons and the font, which are inside the program, and of the ad blocker.
cp -R licenses "$app/Contents/Resources/licenses"
# For `describe-browser check`. Everything else works without it.
if typescript=$(./get-typescript.sh); then
    cp -R "$typescript" "$app/Contents/Resources/typescript"
else
    say_what_is_missing "could not get TypeScript, so \`describe-browser check\` can't check types"
fi

echo "$app"
