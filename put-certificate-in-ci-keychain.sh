#!/bin/sh
# For .github/workflows/release.yml only. Puts the Developer ID certificate, with its private
# key, in a keychain of its own that codesign can use without asking. GitHub throws the
# runner away afterwards. Written here rather than taken from someone else's action, which
# would see the certificate.
#
# Needs DEVELOPER_ID_CERTIFICATE_P12_BASE64, DEVELOPER_ID_CERTIFICATE_PASSWORD and RUNNER_TEMP.
set -eu

keychain="$RUNNER_TEMP/developer-id.keychain-db"
keychain_password=$(openssl rand -base64 32)
certificate_file="$RUNNER_TEMP/developer-id.p12"

security create-keychain -p "$keychain_password" "$keychain"
# Stays unlocked for 6 hours, longer than the job may run.
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"

echo "$DEVELOPER_ID_CERTIFICATE_P12_BASE64" | base64 --decode >"$certificate_file"
security import "$certificate_file" -k "$keychain" -f pkcs12 \
    -P "$DEVELOPER_ID_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
rm "$certificate_file"
# Apple's intermediate certificate, without which the certificate isn't valid. A .p12 from
# Keychain Access often has it already, and importing it twice fails, so only when it's missing.
if ! security find-certificate -c "Developer ID Certification Authority" "$keychain" >/dev/null 2>&1; then
    curl --fail --silent --show-error https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer \
        -o "$RUNNER_TEMP/DeveloperIDG2CA.cer"
    security import "$RUNNER_TEMP/DeveloperIDG2CA.cer" -k "$keychain"
fi

# So that codesign can use the key without a dialog, which nobody could answer.
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" \
    "$keychain" >/dev/null
# Searched first, then the ones that were there.
eval "set -- $(security list-keychains -d user | tr '\n' ' ')"
security list-keychains -d user -s "$keychain" "$@"

security find-identity -v -p codesigning "$keychain"
