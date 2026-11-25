#!/bin/sh
# Builds one macOS app for arm64 and x86_64 on a Mac with Xcode, and joins each pair into a universal binary in dist/
# for package.sh. Run it from the workspace root.
# Usage: build.sh server|client
set -eu

# Usage: universal <output> <aarch64 binary> <x86_64 binary>
universal() {
    lipo -create -output "$1" "$2" "$3"
}

case "${1:-}" in
server)
    for arch in aarch64 x86_64; do
        # dx would otherwise bundle public assets left over from earlier builds.
        rm -rf target/dx/pvcsserver/release/web
        # Passing @server stops dx from picking the server build's features itself, so they're given here.
        dx bundle --web --release --package server --out-dir "dist/server-$arch" \
            @server --target "$arch-apple-darwin" --no-default-features --features server
    done
    mkdir -p dist/server
    cp -a dist/server-aarch64/public dist/server/
    universal dist/server/server dist/server-aarch64/server dist/server-x86_64/server
    ;;
client)
    for arch in aarch64 x86_64; do
        rm -rf target/dx/pvcsgui/release/macos
        dx build --macos --release --package gui --target "$arch-apple-darwin"
        mkdir -p "dist/client-$arch"
        cp -a target/dx/pvcsgui/release/macos/Pvcsgui.app/Contents/. "dist/client-$arch/"
        cargo build --release --package cmd --target "$arch-apple-darwin"
        cp "target/$arch-apple-darwin/release/pvcs" "dist/client-$arch/"
    done
    # package.sh builds the app bundle around these.
    mkdir -p dist/client
    cp -a dist/client-aarch64/Resources/assets dist/client/
    universal dist/client/pvcsgui dist/client-aarch64/MacOS/pvcsgui dist/client-x86_64/MacOS/pvcsgui
    universal dist/client/pvcs dist/client-aarch64/pvcs dist/client-x86_64/pvcs
    ;;
*)
    echo "usage: $0 server|client" >&2
    exit 2
    ;;
esac
