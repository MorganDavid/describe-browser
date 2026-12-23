#!/bin/sh
# Downloads the TypeScript checker that `describe-browser check` uses, once, and
# prints the folder it is in. Mods don't need it to run.
set -eu
cd "$(dirname "$0")"
version=5.9.3
# From https://registry.npmjs.org/typescript/5.9.3, so that nothing else can be
# run by mistake. Change it together with the version.
sha512=jl1vZzPDinLr9eUt3J/t7V6FgNEw9QjvBPdysz9KfQDD41fQrC2Y4vKQdiaUpFT4bXlb1RHhLpp8wtm6M5TgSw==

folder="$PWD/target/typescript-$version"
# A cache, such as the one in CI, can bring back the folder without its files.
if [ ! -f "$folder/lib/tsc.js" ]; then
    rm -rf "$folder"
    mkdir -p target
    work=$(mktemp -d "$PWD/target/typescript.XXXXXX")
    trap 'rm -rf "$work"' EXIT
    curl --fail --silent --show-error --location --output "$work/package.tgz" \
        "https://registry.npmjs.org/typescript/-/typescript-$version.tgz"
    actual=$(openssl dgst -sha512 -binary "$work/package.tgz" | base64 | tr -d '\n')
    if [ "$actual" != "$sha512" ]; then
        echo "TypeScript $version isn't the file we expected, so it was thrown away" >&2
        exit 1
    fi
    mkdir "$work/unpacked"
    tar -xzf "$work/package.tgz" -C "$work/unpacked"
    # Only the checker. The rest is for editors.
    mkdir -p "$work/kept/lib"
    cd "$work/unpacked/package"
    cp package.json LICENSE.txt ThirdPartyNoticeText.txt "$work/kept/"
    cp lib/tsc.js lib/_tsc.js lib/lib.*.d.ts lib/lib.d.ts "$work/kept/lib/"
    # Tests run this several times at once. Unlike mv, rename() never puts it inside a
    # folder that another run has just finished, and fails instead, which is fine.
    perl -e 'rename($ARGV[0], $ARGV[1]) or exit 1' "$work/kept" "$folder" || [ -f "$folder/lib/tsc.js" ]
fi
echo "$folder"
