#!/bin/sh
# Cross-compiles one Windows x64 app into dist/ for package.sh. Run it from the workspace root.
# Usage: build.sh server|client|shawl
set -eu
target=x86_64-pc-windows-msvc

eval "$(cargo xwin env --target "$target")"
# cargo xwin env exports an empty RUSTFLAGS, which would make cargo ignore .cargo/config.toml's +crt-static.
unset RUSTFLAGS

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
