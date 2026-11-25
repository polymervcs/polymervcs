#!/bin/sh
# Has Apple notarize a signed .pkg, then staples the ticket to it so Gatekeeper can check it offline.
# Usage: notarize.sh <pkg>
# APPLE_NOTARY_API_KEY holds the App Store Connect API key, as the JSON that
# `rcodesign encode-app-store-connect-api-key` writes: its issuer_id, key_id and private_key. Without it, the .pkg
# isn't notarized, unless REQUIRE_SIGNING=1.
set -eu
pkg=$1

if [ -z "${APPLE_NOTARY_API_KEY:-}" ]; then
    if [ "${REQUIRE_SIGNING:-0}" = 1 ]; then
        echo "notarize.sh: REQUIRE_SIGNING=1, but APPLE_NOTARY_API_KEY isn't set" >&2
        exit 1
    fi
    echo "notarize.sh: APPLE_NOTARY_API_KEY isn't set, so leaving $pkg unnotarized" >&2
    exit 0
fi

secrets=$(mktemp -d)
trap 'rm -rf "$secrets"' EXIT
printf '%s' "$APPLE_NOTARY_API_KEY" > "$secrets/api-key.json"
plutil -extract private_key raw -o "$secrets/api-key.p8" "$secrets/api-key.json"
set -- --key "$secrets/api-key.p8" \
    --key-id "$(plutil -extract key_id raw -o - "$secrets/api-key.json")" \
    --issuer "$(plutil -extract issuer_id raw -o - "$secrets/api-key.json")"

# The submission's status is checked below, so that the log can be shown when Apple rejects it.
xcrun notarytool submit "$pkg" "$@" --wait --timeout 30m --output-format json > "$secrets/submission.json" || true
id=$(plutil -extract id raw -o - "$secrets/submission.json")
status=$(plutil -extract status raw -o - "$secrets/submission.json")
if [ "$status" != Accepted ]; then
    echo "notarize.sh: notarization of $pkg finished as $status" >&2
    xcrun notarytool log "$id" "$@" >&2 || true
    exit 1
fi
xcrun stapler staple "$pkg"
