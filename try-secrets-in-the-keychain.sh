#!/bin/sh
# Shows when macOS asks for your password about a secret of a mod, with the browser's own code and
# a test entry in your login keychain, which it deletes at the end. There is nothing secret in it.
# See plans/47-secrets-for-mods-in-the-keychain-plan.md.
#
# Usage: ./try-secrets-in-the-keychain.sh [--only-without-dialogs]
#
# Stay at the Mac: macOS shows dialogs, and you say after each step whether it did.
# --only-without-dialogs does only the first check, where macOS can't show any.
set -eu
cd "$(dirname "$0")"

service="Describe mod secrets, only a test"
account="only-a-test/test"
signing_identity="Developer ID Application"
folder=$(mktemp -d)
delete_the_folder() { rm -rf "$folder"; }
trap delete_the_folder EXIT

say_which_check_this_is() {
    echo ""
    echo "== $1"
}

# Each build has a number inside, so that it has another signature, like another version.
build() {
    NUMBER_OF_THE_BUILD=$1 cargo build --quiet --locked --example try_secrets_in_the_keychain
    cp target/debug/examples/try_secrets_in_the_keychain "$folder/build-$1"
}

sign() {
    codesign --force --sign "$2" --identifier com.example.try-secrets-in-the-keychain \
        --options runtime --timestamp=none "$folder/build-$1"
}

ask_whether_there_was_a_dialog() {
    printf 'Expected: %s. Did macOS ask for a password? [y/n] ' "$1"
    read -r answer
    results="$results
$answer  (expected: $1)  $2"
}
results=""

echo "Building two versions of a small program."
build 1
build 2
sign 1 -
sign 2 -

say_which_check_this_is "1. A program saves an entry, reads it, changes it and deletes it. No dialog can show here."
# It stops after 30 seconds, whatever happens.
perl -e 'alarm 30; exec @ARGV' "$folder/build-1" --never-ask \
    delete get save get save-another save get delete delete get
if [ "${1-}" = --only-without-dialogs ]; then
    exit 0
fi

say_which_check_this_is "2. The program is built again, with another signature. Press Deny if macOS asks."
"$folder/build-1" save
"$folder/build-2" get || true
ask_whether_there_was_a_dialog y "another build that isn't signed by you reads it"

say_which_check_this_is "3. The security command reads it. Press Deny if macOS asks."
if security find-generic-password -s "$service" -a "$account" -w >/dev/null 2>&1; then
    echo "it could read it"
else
    echo "it couldn't read it"
fi
ask_whether_there_was_a_dialog y "the security command reads it"
"$folder/build-1" delete

say_which_check_this_is "4. Two versions signed with your Developer ID, like two releases. This matters most."
if security find-identity -v -p codesigning | grep -q "$signing_identity"; then
    echo "Signing. If macOS asks here, it is about codesign using your certificate: allow it. It doesn't count."
    sign 1 "$signing_identity"
    sign 2 "$signing_identity"
    "$folder/build-1" save get
    "$folder/build-2" get save-another save get || true
    ask_whether_there_was_a_dialog n "the next release reads what the one before saved"
    "$folder/build-1" delete
else
    echo "Not done: there is no \"$signing_identity\" certificate on this Mac."
fi

echo ""
echo "What you saw: $results"
