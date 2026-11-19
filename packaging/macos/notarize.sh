#!/bin/sh
# Has Apple notarize a signed .pkg, then staples the ticket to it so Gatekeeper can check it offline.
# Usage: notarize.sh <pkg>
# APPLE_NOTARY_API_KEY holds the App Store Connect API key, as the JSON that
# `rcodesign encode-app-store-connect-api-key` writes. Without it, the .pkg isn't notarized, unless REQUIRE_SIGNING=1.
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
rcodesign notary-submit --api-key-file "$secrets/api-key.json" --max-wait-seconds 1800 --staple "$pkg"
