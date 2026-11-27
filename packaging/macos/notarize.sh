#!/bin/sh
# Has Apple notarize a signed .pkg, then staples the ticket to it so Gatekeeper can check it offline.
# Usage: notarize.sh <pkg>
# notary-api-key.json in the APPLE_SIGNING_DIR folder holds the App Store Connect API key, as the JSON that
# `rcodesign encode-app-store-connect-api-key` writes: its issuer_id, key_id and private_key. Without it, the .pkg
# isn't notarized, unless REQUIRE_SIGNING=1.
set -eu
pkg=$1
signing=${APPLE_SIGNING_DIR:-}
key=$signing/notary-api-key.json

if [ -z "$signing" ] || [ ! -e "$key" ]; then
    if [ "${REQUIRE_SIGNING:-0}" = 1 ]; then
        echo "notarize.sh: REQUIRE_SIGNING=1, but there's no notary API key" >&2
        exit 1
    fi
    echo "notarize.sh: there's no notary API key, so leaving $pkg unnotarized" >&2
    exit 0
fi

secrets=$(mktemp -d)
trap 'rm -rf "$secrets"' EXIT
{
    echo "-----BEGIN PRIVATE KEY-----"
    plutil -extract private_key raw -o - "$key" | tr -d '\n' | fold -w 64
    echo
    echo "-----END PRIVATE KEY-----"
} > "$secrets/api-key.p8"
set -- --key "$secrets/api-key.p8" \
    --key-id "$(plutil -extract key_id raw -o - "$key")" \
    --issuer "$(plutil -extract issuer_id raw -o - "$key")"

# The submission's status is checked below, so that the log can be shown when Apple rejects it.
xcrun notarytool submit "$pkg" "$@" --wait --timeout 30m --output-format json > "$secrets/submission.json" || true
if ! status=$(plutil -extract status raw -o - "$secrets/submission.json" 2> /dev/null); then
    echo "notarize.sh: notarytool didn't submit $pkg" >&2
    cat "$secrets/submission.json" >&2
    exit 1
fi
id=$(plutil -extract id raw -o - "$secrets/submission.json")
if [ "$status" != Accepted ]; then
    echo "notarize.sh: notarization of $pkg finished as $status" >&2
    xcrun notarytool log "$id" "$@" >&2 || true
    exit 1
fi
xcrun stapler staple "$pkg"
