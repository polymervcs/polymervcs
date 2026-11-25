#!/bin/bash
# Runs inside a fresh Tart VM made from a Cirrus Labs Xcode image. It builds, signs and notarizes both macOS
# installers from the source in the "src" share, then copies them to the "out" share. The Rust toolchain, the cargo
# registry and the target folder live in the "cache" share, so later VMs reuse them.
# The signing secrets that sign.sh and notarize.sh read come in through the environment, along with REVISION and
# REQUIRE_SIGNING.
set -euo pipefail
shares="/Volumes/My Shared Files"
export HOME="${HOME:-/Users/$(id -un)}"
export MACOSX_DEPLOYMENT_TARGET=11.0
export RUSTUP_HOME="$shares/cache/rustup"
export CARGO_HOME="$shares/cache/cargo"
export PATH="$CARGO_HOME/bin:$PATH"
# dx has to match the project's pinned dioxus version, so install that release instead of the latest.
dioxus_cli_version=0.7.10

# The shares are mounted shortly after the guest logs in.
for _ in $(seq 60); do
    [ -d "$shares/src" ] && break
    sleep 1
done
mkdir -p "$RUSTUP_HOME" "$CARGO_HOME" "$shares/cache/target"

xcodebuild -version
if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
    curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain none
fi
rustup toolchain install stable --profile minimal --no-self-update
rustup default stable
rustup target add wasm32-unknown-unknown aarch64-apple-darwin x86_64-apple-darwin
if ! dx --version 2>/dev/null | grep -q " $dioxus_cli_version "; then
    cargo install --locked --force --version "$dioxus_cli_version" dioxus-cli
fi

# Building on the VM's own disk is faster than on the share, but the target folder stays on the share.
src="$HOME/src"
# macOS's rsync may be openrsync, which doesn't handle anchored patterns, and the tree has no other folders by these
# names.
rsync -a --delete --exclude .git --exclude target --exclude dist --exclude node_modules "$shares/src/" "$src/"
ln -sfn "$shares/cache/target" "$src/target"
cd "$src"

packaging/macos/build.sh server
packaging/macos/package.sh server
packaging/macos/build.sh client
packaging/macos/package.sh client
cp dist/installer/*.pkg "$shares/out/"
