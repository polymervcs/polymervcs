#!/bin/sh
# Signs macOS code with a Developer ID Application certificate, or a .pkg with a Developer ID Installer certificate.
# Signatures get a secure timestamp from Apple, and code gets the hardened runtime, as notarization requires.
# Usage: sign.sh code|installer <path> [<codesign option>...]
# The certificate is application.p12 or installer.p12 in the APPLE_SIGNING_DIR folder, with its password in
# application.password or installer.password. Without it, code gets an ad-hoc signature and a .pkg is left unsigned,
# unless REQUIRE_SIGNING=1.
set -eu
kind=$1
path=$2
shift 2
signing=${APPLE_SIGNING_DIR:-}

case "$kind" in
code)
    name=application
    identity="Developer ID Application"
    ;;
installer)
    name=installer
    identity="Developer ID Installer"
    ;;
*)
    echo "usage: $0 code|installer <path> [<codesign option>...]" >&2
    exit 2
    ;;
esac

if [ -z "$signing" ] || [ ! -e "$signing/$name.p12" ]; then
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
    exec codesign --force --sign - "$@" "$path"
fi

# Each certificate goes in a keychain of its own, made the first time it's needed, so its identity can't be confused
# with another one.
keychain=${TMPDIR:-/tmp}/polymervcs-$kind.keychain-db
if [ ! -e "$keychain" ]; then
    password=$(cat "$signing/$name.password")
    keychain_password=$(uuidgen)
    certs=$(mktemp -d)
    trap 'rm -rf "$certs"' EXIT
    security create-keychain -p "$keychain_password" "$keychain"
    # Without a timeout, the keychain stays unlocked.
    security set-keychain-settings "$keychain"
    security unlock-keychain -p "$keychain_password" "$keychain"
    # The .p12 may not hold the intermediate certificates that connect it to Apple's root, so they're imported first.
    # Importing the .p12 adds the certificate chain that macOS builds for it, skipping certificates that are already
    # there, so importing one of these after it fails with "The specified item already exists in the keychain".
    for ca in DeveloperIDG2CA DeveloperIDCA; do
        curl -sSfL -o "$certs/$ca.cer" "https://www.apple.com/certificateauthority/$ca.cer"
        security import "$certs/$ca.cer" -k "$keychain"
    done
    security import "$signing/$name.p12" -k "$keychain" -f pkcs12 -P "$password" \
        -T /usr/bin/codesign -T /usr/bin/productsign
    # This lets codesign and productsign use the private key without a dialog asking for permission.
    security set-key-partition-list -S apple-tool:,apple: -s -k "$keychain_password" "$keychain" > /dev/null
    # shellcheck disable=SC2046 # the existing keychains' paths are split into separate arguments.
    security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')
fi

if [ "$kind" = code ]; then
    codesign --force --sign "$identity" --keychain "$keychain" --options runtime --timestamp "$@" "$path"
else
    productsign --sign "$identity" --keychain "$keychain" --timestamp "$@" "$path" "$path.signed"
    mv "$path.signed" "$path"
fi
