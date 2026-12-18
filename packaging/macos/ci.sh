#!/bin/bash
# Runs inside a new Tart VM that vm.sh made from a Cirrus Labs Xcode image. It builds, signs and notarizes the macOS
# installers it's given from the source in the "src" share, then copies them to the "out" share; given test, it runs
# every test in the workspace (packaging/test.sh) instead. The Rust toolchain, the cargo registry and the target folder
# are kept on the cache disk that vm.sh attaches, so later VMs reuse them.
# vm.sh passes CACHE_VOLUME, the name of the cache disk's volume, and APPLE_SIGNING_DIR, the folder of signing files
# that sign.sh and notarize.sh read, along with REVISION, REQUIRE_SIGNING and RELEASE_TESTS, which packaging/test.sh
# reads.
# Usage: ci.sh server|client|test...
set -euo pipefail
: "${1:?usage: ci.sh server|client|test...}"
shares="/Volumes/My Shared Files"
cache=/Volumes/${CACHE_VOLUME:?}
export HOME="${HOME:-/Users/$(id -un)}"
export MACOSX_DEPLOYMENT_TARGET=11.0
export RUSTUP_HOME="$cache/rustup"
export CARGO_HOME="$cache/cargo"
export PATH="$CARGO_HOME/bin:$PATH"
src="$HOME/src"

# The shares are mounted shortly after the guest logs in.
for _ in $(seq 60); do
    [ -d "$shares/src" ] && break
    sleep 1
done
if [ ! -d "$cache" ]; then
    diskutil mount "$CACHE_VOLUME"
fi
# If the guest honours ownership on the volume, its root may not belong to this user.
[ -w "$cache" ] || sudo chown "$(id -un)" "$cache"

# Nothing else trims the target folder, which grows with every run until the cache disk is full, so it's cleared once
# the disk has less than this much free (in GiB) for the run to build in. The space left is logged at the start and
# the end, so a run that fills the disk shows it.
min_free_gib=30
df -h "$cache"
trap 'df -h "$cache"' EXIT
free_kib=$(df -Pk "$cache" | awk 'NR == 2 { print $4 }')
if [ "$free_kib" -lt $(( min_free_gib * 1024 * 1024 )) ]; then
    echo "The cache disk has less than ${min_free_gib}G free, so its target folder is cleared."
    rm -rf "$cache/target"
    df -h "$cache"
fi

# macOS's rsync may be openrsync, which doesn't handle anchored patterns, and the tree has no other folders by these
# names.
rsync -a --delete --exclude .git --exclude target --exclude dist --exclude node_modules "$shares/src/" "$src/"
mkdir -p "$cache/target"
# rsync leaves an excluded target in place, and ln puts its link inside a target that's already a folder or a link to
# one, which once left a link named target in the cache's target folder. Both are removed so the link is made afresh.
rm -rf "$src/target"
if [ -L "$cache/target/target" ]; then
    rm "$cache/target/target"
fi
ln -s "$cache/target" "$src/target"

xcodebuild -version
if [ ! -e "$CARGO_HOME/env" ]; then
    curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain none
fi
rustup toolchain install stable --profile minimal
rustup default stable
rustup target add wasm32-unknown-unknown aarch64-apple-darwin x86_64-apple-darwin
rustup component add llvm-tools clippy

cd "$src"
built=
for product in "$@"; do
    case "$product" in
    test)
        # cargo-binstall fetches cargo-nextest's release build. Both are fetched afresh each run, as on Linux.
        binstall_zip=$(mktemp)
        curl -sSfL -o "$binstall_zip" \
            https://github.com/cargo-bins/cargo-binstall/releases/latest/download/cargo-binstall-universal-apple-darwin.zip
        unzip -o -q "$binstall_zip" cargo-binstall -d "$CARGO_HOME/bin"
        rm "$binstall_zip"
        cargo binstall --no-confirm --locked --disable-telemetry cargo-nextest
        packaging/test.sh
        ;;
    *)
        # dx has to match the project's dioxus version, so install the release that Cargo.lock has instead of the
        # latest.
        dioxus_cli_version=$(awk -F'"' '$0 == "name = \"dioxus\"" { getline; print $2 }' Cargo.lock)
        if ! dx --version 2>/dev/null | grep -q " $dioxus_cli_version "; then
            cargo install --locked --force --version "$dioxus_cli_version" dioxus-cli
        fi
        packaging/macos/build.sh "$product"
        packaging/macos/package.sh "$product"
        built=1
        ;;
    esac
done
if [ -n "$built" ]; then
    cp dist/installer/*.pkg "$shares/out/"
fi
