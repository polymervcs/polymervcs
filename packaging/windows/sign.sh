#!/bin/sh
# Signs and timestamps Windows executables with Azure Artifact Signing, through SignTool and Microsoft's Artifact
# Signing dlib. It runs in the Windows runner's container, where ci.cmd's Visual Studio environment puts SignTool on
# PATH.
# Usage: sign.sh <description> <file>...
# The dlib reads the service principal from AZURE_TENANT_ID, AZURE_CLIENT_ID and AZURE_CLIENT_SECRET, and the account
# comes from AZURE_SIGNING_ENDPOINT, AZURE_SIGNING_ACCOUNT and AZURE_SIGNING_PROFILE. Without the secrets the files are
# left unsigned, unless REQUIRE_SIGNING=1.
set -eu
description=$1
shift
dlib=C:/ArtifactSigning/bin/x64/Azure.CodeSigning.Dlib.dll

if [ -z "${AZURE_CLIENT_SECRET:-}" ]; then
    if [ "${REQUIRE_SIGNING:-0}" = 1 ]; then
        echo "sign.sh: REQUIRE_SIGNING=1, but AZURE_CLIENT_SECRET isn't set" >&2
        exit 1
    fi
    echo "sign.sh: AZURE_CLIENT_SECRET isn't set, so leaving $* unsigned" >&2
    exit 0
fi

endpoint=${AZURE_SIGNING_ENDPOINT:?}
case "$endpoint" in
https://*) ;;
*) endpoint=https://$endpoint ;;
esac
metadata=$(mktemp)
trap 'rm -f "$metadata"' EXIT
# Only the service principal from the environment is used, so a missing variable fails at once instead of falling
# through to other ways of signing in.
cat > "$metadata" << EOF
{
    "Endpoint": "$endpoint",
    "CodeSigningAccountName": "${AZURE_SIGNING_ACCOUNT:?}",
    "CertificateProfileName": "${AZURE_SIGNING_PROFILE:?}",
    "ExcludeCredentials": [
        "ManagedIdentityCredential",
        "WorkloadIdentityCredential",
        "SharedTokenCacheCredential",
        "VisualStudioCredential",
        "VisualStudioCodeCredential",
        "AzureCliCredential",
        "AzurePowerShellCredential",
        "AzureDeveloperCliCredential",
        "InteractiveBrowserCredential"
    ]
}
EOF

# Git's bash would otherwise turn SignTool's /options into paths. The description is the program name UAC shows.
MSYS_NO_PATHCONV=1 signtool.exe sign /fd SHA256 /tr http://timestamp.acs.microsoft.com /td SHA256 \
    /d "$description" /du https://polymervcs.com \
    /dlib "$(cygpath -w "$dlib")" /dmdf "$(cygpath -w "$metadata")" \
    "$@"
