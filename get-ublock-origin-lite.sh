#!/bin/sh
# Downloads uBlock Origin Lite, the ad blocker that the browser comes with, once, and
# prints the folder it is in: a site mod with the files of its makers, without the rules that
# stop songs on Spotify, and our mod.json. To update it, change the version and the checksum.
set -eu
cd "$(dirname "$0")"
version=2026.1210.1510
# GitHub shows it beside the file, so that nothing else can be shipped by mistake:
# https://github.com/uBlockOrigin/uBOL-home/releases/tag/2026.1210.1510
sha256=d6f9cb5c2a72015495d78e7ea241a753765397fb5c3054438d134506aea62b5b

# The name says what we changed, so that a folder from before that isn't used.
folder="$PWD/target/ublock-origin-lite-$version-that-lets-spotify-play-songs"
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
    # On Spotify, these rules put a silent second in the place of ads. But in WebKit, songs are
    # loaded in the same way from the same addresses, so Spotify "can't play this right now".
    # The rules for addresses that only have ads stay. Each rule is a line.
    rules="$work/mod/rulesets/main/ublock-filters.json"
    for address_of_songs in akamaized.net/audio/ scdn.co/audio/ spotifycdn.com/audio/; do
        rule='"initiatorDomains":["open.spotify.com"],"resourceTypes":["media"],"urlFilter":"||'$address_of_songs'"'
        if [ "$(grep -cF "$rule" "$rules")" != 1 ]; then
            echo "uBlock Origin Lite $version has changed its rule for songs on Spotify from $address_of_songs, so look at $0 again" >&2
            exit 1
        fi
        grep -vF "$rule" "$rules" > "$work/rules.json"
        mv "$work/rules.json" "$rules"
    done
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
