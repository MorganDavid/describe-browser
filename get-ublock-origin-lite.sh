#!/bin/sh
# Downloads uBlock Origin Lite, the ad blocker that the browser comes with, once, and
# prints the folder it is in: a site mod with the files of its makers, with one more rule,
# which allows everything on Spotify, and our mod.json. To update it, change the version and the checksum.
set -eu
cd "$(dirname "$0")"
version=2026.1210.1510
# GitHub shows it beside the file, so that nothing else can be shipped by mistake:
# https://github.com/uBlockOrigin/uBOL-home/releases/tag/2026.1210.1510
sha256=d6f9cb5c2a72015495d78e7ea241a753765397fb5c3054438d134506aea62b5b

# The name says what we changed, so that a folder from before that isn't used.
folder="$PWD/target/ublock-origin-lite-$version-that-allows-everything-on-spotify"
# A cache, such as the one in CI, can bring back the folder without its files.
if [ ! -f "$folder/mod.json" ]; then
    rm -rf "$folder"
    mkdir -p target
    work=$(mktemp -d "$PWD/target/ublock-origin-lite.XXXXXX")
    trap 'rm -rf "$work"' EXIT
    curl --fail --silent --show-error --location --output "$work/safari.zip" \
        "https://github.com/uBlockOrigin/uBOL-home/releases/download/$version/uBOLite_$version.safari.zip"
    actual=$(openssl dgst -sha256 -r "$work/safari.zip" | cut -d ' ' -f 1)
    if [ "$actual" != "$sha256" ]; then
        echo "uBlock Origin Lite $version isn't the file we expected, so it was thrown away" >&2
        exit 1
    fi
    unzip -q "$work/safari.zip" -d "$work/mod"
    # On Spotify, it puts a silent second in the place of ads. But in WebKit, songs are loaded in
    # the same way from the same addresses, so Spotify "can't play this right now". This rule is
    # above all others, and allows everything that a page of Spotify loads. The file is a list
    # with "[" as its first line.
    rules="$work/mod/rulesets/main/ublock-filters.json"
    if [ "$(head -n 1 "$rules")" != "[" ]; then
        echo "uBlock Origin Lite $version writes its rules in another way, so look at $0 again" >&2
        exit 1
    fi
    {
        echo '['
        echo '{"action":{"type":"allowAllRequests"},"condition":{"resourceTypes":["main_frame"],"urlFilter":"||open.spotify.com^"},"id":1000000,"priority":2147483647},'
        tail -n +2 "$rules"
    } > "$work/rules.json"
    mv "$work/rules.json" "$rules"
    cat > "$work/mod/mod.json" <<'MOD'
{
  "title": "uBlock Origin Lite",
  "description": "Blocks ads and trackers on every website.",
  "type": "site",
  "permissions": ["site:access:all"]
}
MOD
    # Tests run this several times at once. Unlike mv, rename() never puts it inside a
    # folder that another run has just finished, and fails instead, which is fine.
    perl -e 'rename($ARGV[0], $ARGV[1]) or exit 1' "$work/mod" "$folder" || [ -f "$folder/mod.json" ]
fi
echo "$folder"
