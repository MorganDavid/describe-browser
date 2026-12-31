#!/bin/sh
# Makes a release of the version in Cargo.toml: tests, builds, signs with your Developer ID,
# notarises, and leaves target/release/Describe.dmg. With --publish, it also publishes
# it as a GitHub release, with its section of CHANGELOG.md as the notes, and makes the tag.
# .github/workflows/release.yml runs it with --publish when you push to the branch release.
#
# Usage: ./release.sh [--publish]
#
# It needs the certificate "Developer ID Application" in a keychain, and a notary login: the
# App Store Connect API key in NOTARY_API_KEY_P8_BASE64, NOTARY_API_KEY_ID and
# NOTARY_API_ISSUER_ID if they are set, else the keychain profile change-browse-notary.
# --publish needs `gh`, logged in, or GH_TOKEN.
set -eu
cd "$(dirname "$0")"
project=$PWD

publish=false
case "${1-}" in
--publish) publish=true ;;
"") ;;
*)
    echo "usage: ./release.sh [--publish]" >&2
    exit 2
    ;;
esac

signing_identity="Developer ID Application"
notary_keychain_profile=change-browse-notary
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
tag="v$version"
app="$project/target/release/Describe.app"
disk_image="$project/target/release/Describe.dmg"

stop() {
    echo "stopped: $1" >&2
    exit 1
}

say_which_step_this_is() {
    echo "" >&2
    echo "== $1" >&2
}

temporary_folder=$(mktemp -d)
mounted_disk_image="$temporary_folder/mounted-disk-image"
remove_the_temporary_folder() {
    if [ -d "$mounted_disk_image" ]; then
        hdiutil detach -quiet "$mounted_disk_image" 2>/dev/null || true
    fi
    rm -rf "$temporary_folder"
}
trap remove_the_temporary_folder EXIT

# Prints the lines under "## <version>" in CHANGELOG.md, up to the next version.
print_the_change_notes_of_this_version() {
    awk -v heading="## $version" '
        $0 == heading { inside = 1; next }
        inside && /^## / { exit }
        inside { print }
    ' CHANGELOG.md
}

# 1. Checks, which take seconds, before the slow part.

stop_if_the_working_folder_has_changes_that_are_not_committed() {
    if [ -n "$(git status --porcelain)" ]; then
        git status --short >&2
        stop "commit these first, so that the release is a commit that anyone can build again"
    fi
}

stop_if_this_version_was_released_before() {
    if git rev-parse -q --verify "refs/tags/$tag" >/dev/null ||
        git ls-remote --exit-code --tags origin "refs/tags/$tag" >/dev/null 2>&1; then
        stop "the tag $tag exists already. Set a new version in Cargo.toml"
    fi
}

stop_if_this_version_has_no_change_notes() {
    if ! print_the_change_notes_of_this_version | grep -q '[^[:space:]]'; then
        stop "CHANGELOG.md has no notes under \"## $version\". Write what changed"
    fi
}

stop_if_there_is_no_developer_id_certificate() {
    if ! security find-identity -v -p codesigning | grep -q "$signing_identity"; then
        stop "no valid \"$signing_identity\" certificate in a keychain. See plans/31-ready-for-release-plan.md"
    fi
}

stop_if_github_cannot_be_reached_for_publishing() {
    if [ "$publish" = true ] && ! gh auth status >/dev/null 2>&1; then
        stop "\`gh\` isn't logged in, so it can't publish. Run \`gh auth login\`, or set GH_TOKEN"
    fi
}

say_which_step_this_is "Checking that $version can be released"
stop_if_the_working_folder_has_changes_that_are_not_committed
stop_if_this_version_was_released_before
stop_if_this_version_has_no_change_notes
stop_if_there_is_no_developer_id_certificate
stop_if_github_cannot_be_reached_for_publishing
commit=$(git rev-parse HEAD)

# 2. Unit tests. tests/site_mods_in_webkit.rs opens the real browser, so you run it locally.

say_which_step_this_is "Unit tests"
cargo test --locked --bin describe-browser
cargo test --locked --test pinned_versions

# 3. Build, with the ad blocker and TypeScript, and 4. the version, which make-app.sh sets.

say_which_step_this_is "Building"
# So that the secrets of mods are kept in the Keychain: see src/secrets_of_mods.rs.
DESCRIBE_IS_A_RELEASE=yes cargo build --locked --release
./make-app.sh release --stop-if-anything-is-missing >/dev/null

# 5. Sign, with the hardened runtime that notarising needs.

say_which_step_this_is "Signing"
codesign --force --options runtime --timestamp --entitlements macos/entitlements.plist \
    --sign "$signing_identity" "$app"
codesign --verify --strict --verbose=2 "$app"

# 6. Try the signed program. Without a browser open, `check` can only check types, and says it
# couldn't tell (2). But macOS kills a program that its signature doesn't allow, before it
# says anything, so this shows that the hardened runtime lets it start.

say_which_step_this_is "Starting the signed program"
mkdir "$temporary_folder/empty-setup-folder"
exit_code=0
"$app/Contents/MacOS/describe-browser" check --config "$temporary_folder/empty-setup-folder" \
    >/dev/null 2>&1 || exit_code=$?
if [ "$exit_code" -gt 2 ]; then
    stop "the signed program didn't start (exit code $exit_code). Is macos/entitlements.plist missing something?"
fi

# 7. The disk image, with a link to Applications to drag the app to.

say_which_step_this_is "Making the disk image"
mkdir "$temporary_folder/disk-image-contents"
cp -R "$app" "$temporary_folder/disk-image-contents/"
ln -s /Applications "$temporary_folder/disk-image-contents/Applications"
rm -f "$disk_image"
hdiutil create -quiet -volname Describe -srcfolder "$temporary_folder/disk-image-contents" \
    -format UDZO "$disk_image"
codesign --force --timestamp --sign "$signing_identity" "$disk_image"

# 8. Notarise: Apple scans it for malware, then we attach its answer, so that it opens offline.

say_which_step_this_is "Notarising, which takes a few minutes"
if [ -n "${NOTARY_API_KEY_P8_BASE64-}" ]; then
    echo "$NOTARY_API_KEY_P8_BASE64" | base64 --decode >"$temporary_folder/notary-api-key.p8"
    set -- --key "$temporary_folder/notary-api-key.p8" --key-id "${NOTARY_API_KEY_ID:?}" \
        --issuer "${NOTARY_API_ISSUER_ID:?}"
else
    set -- --keychain-profile "$notary_keychain_profile"
fi
xcrun notarytool submit "$disk_image" "$@" --wait --output-format json \
    >"$temporary_folder/notary-answer.json" || true
submission_id=$(plutil -extract id raw "$temporary_folder/notary-answer.json" 2>/dev/null || true)
submission_status=$(plutil -extract status raw "$temporary_folder/notary-answer.json" 2>/dev/null || true)
if [ "$submission_status" != Accepted ]; then
    cat "$temporary_folder/notary-answer.json" >&2
    if [ -n "$submission_id" ]; then
        xcrun notarytool log "$submission_id" "$@" >&2 || true
    fi
    stop "Apple didn't notarise it (${submission_status:-no answer})"
fi
xcrun stapler staple "$disk_image"

# 9. Check it as a stranger's Mac would.

say_which_step_this_is "Checking it as another Mac would"
spctl --assess --type open --context context:primary-signature --verbose "$disk_image"
mkdir "$mounted_disk_image"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mounted_disk_image" "$disk_image"
spctl --assess --type execute --verbose=2 "$mounted_disk_image/Describe.app"
hdiutil detach -quiet "$mounted_disk_image"
rmdir "$mounted_disk_image"

# 10. Publish, at once, not as a draft. This makes the tag too, on the commit that was built.

if [ "$publish" = false ]; then
    echo "" >&2
    echo "Made $disk_image, version $version. Not published: that needs --publish." >&2
    exit 0
fi
say_which_step_this_is "Publishing $tag"
print_the_change_notes_of_this_version >"$temporary_folder/change-notes.md"
gh release create "$tag" "$disk_image" --target "$commit" --title "$version" \
    --notes-file "$temporary_folder/change-notes.md"
