#!/bin/sh
# Runs clippy on common, then every test in the workspace, and fails if clippy warns or any test fails. CI runs it on
# Linux (docker/test/Dockerfile), macOS (packaging/macos/ci.sh) and Windows (packaging/windows/ci.sh) before any build
# starts. Run it from the workspace root, with clippy and cargo-nextest installed.
# The features are every crate's native ones: the desktop client's and the server's, but not the server's wasm client
# (server/web). nextest runs each test in its own process, which keeps common's process-wide statics apart, but it
# doesn't run doc tests, so cargo test runs those. --no-tests=warn lets the run pass while there are no tests yet.
# With RELEASE_TESTS=1, everything is built with the release profile, as the installers are, so the tests check the
# optimized code that ships, without debug assertions. The release workflow (.github/workflows/release.yaml) sets it.
set -eu
profile=
if [ "${RELEASE_TESTS:-}" = 1 ]; then
    profile=--release
fi
# Only common's warnings fail it for now, as server and gui still have clippy's default warnings to clean up. Each system
# runs it, as some of common's code is only built on one. --all-targets takes in the tests.
cargo clippy -p common --all-targets --locked ${profile:+"$profile"} --no-default-features --features desktop,server \
    -- -D warnings
features=gui/desktop,cmd/non-wasm,server/server,common/desktop,common/server
cargo nextest run --workspace --locked ${profile:+"$profile"} --no-default-features --features "$features" \
    --no-fail-fast --no-tests=warn
cargo test --workspace --doc --locked ${profile:+"$profile"} --no-default-features --features "$features"
