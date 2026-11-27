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
    P12_PASSWORD=$(cat "$signing/$name.password")
    export P12_PASSWORD
    keychain_password=$(uuidgen)
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    # security import fails with "The specified item already exists in the keychain" if the .p12 holds an item twice,
    # or holds one of the intermediate certificates imported below. So the .p12 is rebuilt with only the private key
    # and its own certificate, once each. macOS's own openssl writes a .p12 that security can read.
    {
        /usr/bin/openssl pkcs12 -in "$signing/$name.p12" -passin env:P12_PASSWORD -nocerts -nodes
        /usr/bin/openssl pkcs12 -in "$signing/$name.p12" -passin env:P12_PASSWORD -clcerts -nokeys
    } > "$work/identity.pem"
    awk '/^-----BEGIN /{pem = ""} {pem = pem $0 "\n"} /^-----END / && !seen[pem]++ {printf "%s", pem}' \
        "$work/identity.pem" > "$work/unique.pem"
    rm "$work/identity.pem"
    /usr/bin/openssl pkcs12 -export -in "$work/unique.pem" -passout env:P12_PASSWORD -out "$work/$name.p12"
    rm "$work/unique.pem"
    security create-keychain -p "$keychain_password" "$keychain"
    # Without a timeout, the keychain stays unlocked.
    security set-keychain-settings "$keychain"
    security unlock-keychain -p "$keychain_password" "$keychain"
    security import "$work/$name.p12" -k "$keychain" -f pkcs12 -P "$P12_PASSWORD" \
        -T /usr/bin/codesign -T /usr/bin/productsign
    # This lets codesign and productsign use the private key without a dialog asking for permission.
    security set-key-partition-list -S apple-tool:,apple: -s -k "$keychain_password" "$keychain" > /dev/null
    # The .p12 may not hold the intermediate certificates that connect it to Apple's root.
    for ca in DeveloperIDG2CA DeveloperIDCA; do
        curl -sSfL -o "$work/$ca.cer" "https://www.apple.com/certificateauthority/$ca.cer"
        security import "$work/$ca.cer" -k "$keychain"
    done
    # shellcheck disable=SC2046 # the existing keychains' paths are split into separate arguments.
    security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')
fi

if [ "$kind" = code ]; then
    codesign --force --sign "$identity" --keychain "$keychain" --options runtime --timestamp "$@" "$path"
else
    productsign --sign "$identity" --keychain "$keychain" --timestamp "$@" "$path" "$path.signed"
    mv "$path.signed" "$path"
fi
