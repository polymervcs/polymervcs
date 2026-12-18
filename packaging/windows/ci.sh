#!/bin/bash
# Runs inside the Windows container that container.ps1 starts, in the Visual Studio environment that ci.cmd sets up. It
# builds and signs the Windows installers it's given from the source in C:\src, then copies them to C:\out, using the
# Rust toolchain and dx in the image; given test, it runs every test in the workspace (packaging/test.sh) instead. The source is copied onto the cache volume next to its target folder, and the
# cargo registry is kept there too, so later containers reuse them.
# container.ps1 passes REVISION, REQUIRE_SIGNING, RELEASE_TESTS (which packaging/test.sh reads) and the Azure settings
# that sign.sh reads.
# Usage: ci.sh server|client|test...
set -euo pipefail
: "${1:?usage: ci.sh server|client|test...}"
cache=C:/cache
src=$cache/src
# The toolchain's rustup and cargo are in the image's CARGO_HOME, on PATH. Pointing CARGO_HOME at the volume moves
# only the registry there.
export CARGO_HOME=$cache/cargo
# aws-lc-sys then uses the NASM objects that ship in the crate, so NASM doesn't have to be installed.
export AWS_LC_SYS_PREBUILT_NASM=1
# Git's bash puts its usr/bin, which has coreutils' link.exe, ahead of the Visual Studio tools on PATH, and rustc takes
# the first link.exe on PATH in a Visual Studio environment. VsDevCmd.bat sets VCToolsInstallDir, with a trailing \.
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="${VCToolsInstallDir:?run ci.sh through ci.cmd}bin\\Hostx64\\x64\\link.exe"

# The tree has no other folders by the excluded names.
mkdir -p "$src"
find "$src" -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} +
tar -C C:/src --exclude=.git --exclude=target --exclude=dist --exclude=node_modules -cf - . | tar -C "$src" -xf -

rustc --version
dx --version

# What building any installer needs, done before the first one.
prepared=
prepare_packaging() {
    [ -z "$prepared" ] || return 0
    prepared=1
    # The server ships with the newest shawl.
    SHAWL_VERSION=$(cargo search shawl --limit 5 | sed -n 's/^shawl = "\([^"]*\)".*/\1/p')
    export SHAWL_VERSION
    : "${SHAWL_VERSION:?couldn't find shawl's newest version on crates.io}"
    # Setup unpacks NSIS's plugin DLLs to a temp folder, where Smart App Control can block unsigned ones.
    packaging/windows/sign.sh "PolymerVCS Setup" C:/NSIS/Plugins/x86-unicode/*.dll
}

cd "$src"
for product in "$@"; do
    if [ "$product" = test ]; then
        # cargo-binstall, in the image, fetches cargo-nextest's release build afresh each run, as on Linux. It goes in
        # CARGO_HOME's bin on the cache volume.
        cargo binstall --no-confirm --locked --disable-telemetry cargo-nextest
        PATH="$CARGO_HOME/bin:$PATH" packaging/test.sh
        continue
    fi
    prepare_packaging
    packaging/windows/build.sh "$product"
    case "$product" in
    server)
        # shawl runs the server as a Windows service. It's built once for each version and kept on the cache volume.
        shawl=$cache/shawl-$SHAWL_VERSION
        if [ ! -e "$shawl" ]; then
            packaging/windows/build.sh shawl
            rm -rf "$shawl.partial"
            cp -a dist/shawl "$shawl.partial"
            mv "$shawl.partial" "$shawl"
        fi
        cp "$shawl/bin/shawl.exe" dist/server/
        cp "$shawl/LICENSE" dist/server/shawl-LICENSE
        cp C:/simplesc/License.txt dist/server/simplesc-LICENSE
        ;;
    client)
        # Microsoft signed it, so it isn't signed again.
        cp C:/webview2/MicrosoftEdgeWebview2Setup.exe dist/client/
        ;;
    esac
    packaging/windows/package.sh "$product"
done
if [ -n "$prepared" ]; then
    cp dist/installer/*.exe C:/out/
fi
