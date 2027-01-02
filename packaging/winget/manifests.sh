#!/bin/sh
# Fills in the WinGet manifests beside this script for a release, ready to submit to microsoft/winget-pkgs.
# Usage: manifests.sh <version> <folder of the release's installers> <output folder>
# Each package gets a folder of its own in the output folder, named after its identifier.
set -eu
version=${1:?usage: manifests.sh <version> <installers> <output>}
installers=${2:?usage: manifests.sh <version> <installers> <output>}
output=${3:?usage: manifests.sh <version> <installers> <output>}
templates=$(dirname "$0")

for folder in "$templates"/*/; do
    package=$(basename "$folder")
    # The installer's name is the end of its URL.
    installer=$(sed -n 's|.*InstallerUrl: .*/||p' "$folder/$package.installer.yaml" | sed "s/@VERSION@/$version/g")
    sha256=$(sha256sum "$installers/$installer")
    sha256=$(printf '%s' "${sha256%% *}" | tr '[:lower:]' '[:upper:]')
    mkdir -p "$output/$package"
    for manifest in "$folder"*.yaml; do
        sed -e "s/@VERSION@/$version/g" -e "s/@SHA256@/$sha256/g" "$manifest" \
            > "$output/$package/$(basename "$manifest")"
    done
    echo "$package $version: $installer"
done
