#!/bin/sh
# Signs a Windows app that build.sh put in dist/, then builds and signs its NSIS installer into dist/installer.
# Run it from the workspace root.
# Usage: package.sh server|client
set -eu
version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml)
revision=${REVISION:-1}

case "${1:-}" in
server)
    packaging/windows/sign.sh "PolymerVCS Server" dist/server/server.exe dist/server/shawl.exe
    ;;
client)
    packaging/windows/sign.sh PolymerVCS dist/client/pvcsgui.exe dist/client/pvcs.exe
    ;;
*)
    echo "usage: $0 server|client" >&2
    exit 2
    ;;
esac

mkdir -p dist/installer
# Windows version numbers are four numbers, so they leave out any semver pre-release.
makensis -WX -DVERSION="$version" -DREVISION="$revision" -DFILE_VERSION="${version%%[-+]*}.$revision" "packaging/windows/$1.nsi"
