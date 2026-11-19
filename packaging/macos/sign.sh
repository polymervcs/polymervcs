#!/bin/sh
# Signs macOS code with a Developer ID Application certificate, or a .pkg with a Developer ID Installer certificate,
# using rcodesign. Signatures get a secure timestamp from Apple, and code gets the hardened runtime, as notarization
# requires.
# Usage: sign.sh code|installer <path> [<rcodesign sign option>...]
# The certificate is a base64-encoded .p12 in APPLE_APPLICATION_P12 or APPLE_INSTALLER_P12, with its password in
# APPLE_APPLICATION_P12_PASSWORD or APPLE_INSTALLER_P12_PASSWORD. Without it, code gets an ad-hoc signature and a .pkg
# is left unsigned, unless REQUIRE_SIGNING=1.
set -eu
kind=$1
path=$2
shift 2

case "$kind" in
code)
    p12=${APPLE_APPLICATION_P12:-}
    password=${APPLE_APPLICATION_P12_PASSWORD:-}
    ;;
installer)
    p12=${APPLE_INSTALLER_P12:-}
    password=${APPLE_INSTALLER_P12_PASSWORD:-}
    ;;
*)
    echo "usage: $0 code|installer <path> [<rcodesign sign option>...]" >&2
    exit 2
    ;;
esac

if [ -z "$p12" ]; then
    if [ "${REQUIRE_SIGNING:-0}" = 1 ]; then
        echo "sign.sh: REQUIRE_SIGNING=1, but there's no $kind signing certificate" >&2
        exit 1
    fi
    if [ "$kind" = installer ]; then
        echo "sign.sh: there's no installer signing certificate, so leaving $path unsigned" >&2
        exit 0
    fi
    # Apple silicon Macs won't run code without a signature.
    echo "sign.sh: there's no code signing certificate, so signing $path ad hoc" >&2
    exec rcodesign sign "$@" "$path"
fi

secrets=$(mktemp -d)
trap 'rm -rf "$secrets"' EXIT
printf '%s' "$p12" | base64 -d > "$secrets/certificate.p12"
printf '%s' "$password" > "$secrets/password"
if [ "$kind" = code ]; then
    set -- --code-signature-flags runtime "$@"
fi
rcodesign sign --p12-file "$secrets/certificate.p12" --p12-password-file "$secrets/password" "$@" "$path"
