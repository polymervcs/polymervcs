#!/bin/bash
# Runs inside a new Tart VM that vm.sh made from a Cirrus Labs Xcode image. It builds, signs and notarizes one macOS
# installer from the source in the "src" share, then copies it to the "out" share. The Rust toolchain, the cargo
# registry and the target folder are copied in from the "cache" share and saved back to it, so later VMs reuse them.
# vm.sh passes APPLE_SIGNING_DIR, the folder of signing files that sign.sh and notarize.sh read, along with REVISION
# and REQUIRE_SIGNING.
# Usage: ci.sh server|client
set -euo pipefail
product=${1:?usage: ci.sh server|client}
shares="/Volumes/My Shared Files"
export HOME="${HOME:-/Users/$(id -un)}"
export MACOSX_DEPLOYMENT_TARGET=11.0
export RUSTUP_HOME="$HOME/.rustup"
export CARGO_HOME="$HOME/.cargo"
export PATH="$CARGO_HOME/bin:$PATH"
src="$HOME/src"
# dx has to match the project's pinned dioxus version, so install that release instead of the latest.
dioxus_cli_version=0.7.10

# Usage: restore|save <folder> <name in the cache share>
restore() {
    mkdir -p "$1"
    if [ -d "$shares/cache/$2" ]; then
        rsync -a "$shares/cache/$2/" "$1/"
    fi
}
save() {
    mkdir -p "$shares/cache/$2"
    rsync -a --delete "$1/" "$shares/cache/$2/"
}

# The shares are mounted shortly after the guest logs in.
for _ in $(seq 60); do
    [ -d "$shares/src" ] && break
    sleep 1
done

rsync -a --delete --exclude .git --exclude target --exclude dist --exclude node_modules "$shares/src/" "$src/"
restore "$RUSTUP_HOME" rustup
restore "$CARGO_HOME" cargo
restore "$src/target" target

xcodebuild -version
if [ ! -e "$CARGO_HOME/env" ]; then
    curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain none
fi
rustup toolchain install stable --profile minimal --no-self-update
rustup default stable
rustup target add wasm32-unknown-unknown aarch64-apple-darwin x86_64-apple-darwin
rustup component add llvm-tools
if ! dx --version 2>/dev/null | grep -q " $dioxus_cli_version "; then
    cargo install --locked --force --version "$dioxus_cli_version" dioxus-cli
fi
save "$RUSTUP_HOME" rustup
save "$CARGO_HOME" cargo

# Building on the VM's own disk is faster than on the share, but the target folder stays on the share.
# macOS's rsync may be openrsync, which doesn't handle anchored patterns, and the tree has no other folders by these
# names.
cd "$src"
packaging/macos/build.sh "$product"
save "$CARGO_HOME" cargo
save "$src/target" target
packaging/macos/package.sh "$product"
cp dist/installer/*.pkg "$shares/out/"
