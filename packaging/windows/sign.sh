#!/bin/sh
# Signs and timestamps Windows executables with Azure Artifact Signing.
# Usage: sign.sh <description> <file>...
# jsign reads the service principal from AZURE_TENANT_ID, AZURE_CLIENT_ID and AZURE_CLIENT_SECRET. Without them the
# files are left unsigned, unless REQUIRE_SIGNING=1.
set -eu
description=$1
shift

if [ -z "${AZURE_CLIENT_SECRET:-}" ]; then
    if [ "${REQUIRE_SIGNING:-0}" = 1 ]; then
        echo "sign.sh: REQUIRE_SIGNING=1, but AZURE_CLIENT_SECRET isn't set" >&2
        exit 1
    fi
    echo "sign.sh: AZURE_CLIENT_SECRET isn't set, so leaving $* unsigned" >&2
    exit 0
fi

# The description is the program name UAC shows.
exec jsign --storetype TRUSTEDSIGNING \
    --keystore "${AZURE_SIGNING_ENDPOINT:?}" \
    --alias "${AZURE_SIGNING_ACCOUNT:?}/${AZURE_SIGNING_PROFILE:?}" \
    --name "$description" \
    --url https://polymervcs.com \
    "$@"
