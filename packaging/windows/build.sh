#!/bin/sh
# Builds one Windows x64 app into dist/ for package.sh. Windows apps are only built on Windows, in the Windows runner's
# container, where ci.sh runs this from the workspace root in a Visual Studio x64 environment.
# Usage: build.sh server|client|shawl
set -eu
target=x86_64-pc-windows-msvc

case "$(uname -s)" in
MINGW* | MSYS*) ;;
*)
    echo "build.sh: Windows apps are only built on Windows" >&2
    exit 1
    ;;
esac

case "${1:-}" in
server)
    # dx would otherwise bundle public assets left over from earlier builds.
    rm -rf target/dx/pvcsserver/release/web
    # Passing @server stops dx from picking the server build's features itself, so they're given here.
    dx bundle --web --release --package server --out-dir dist/server @server --target "$target" --no-default-features --features server
    ;;
client)
    rm -rf target/dx/pvcsgui/release/windows/app
    dx build --windows --release --package gui --target "$target"
    mkdir -p dist/client
    cp -a target/dx/pvcsgui/release/windows/app/. dist/client/
    cargo build --release --package cmd --target "$target"
    cp "target/$target/release/pvcs.exe" dist/client/
    ;;
shawl)
    cargo install --locked --no-track "shawl@$SHAWL_VERSION" --target "$target" --root dist/shawl
    # Its MIT licence has to ship with it.
    cp "$CARGO_HOME"/registry/src/*/"shawl-$SHAWL_VERSION/LICENSE" dist/shawl/
    ;;
*)
    echo "usage: $0 server|client|shawl" >&2
    exit 2
    ;;
esac
