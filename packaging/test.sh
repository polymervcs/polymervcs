#!/bin/sh
# Runs every test in the workspace, and fails if any test fails. CI runs it on Linux (docker/test/Dockerfile), macOS
# (packaging/macos/ci.sh) and Windows (packaging/windows/ci.sh) before any build starts. Run it from the workspace root,
# with cargo-nextest installed.
# The features are every crate's native ones: the desktop client's and the server's, but not the server's wasm client
# (server/web). nextest runs each test in its own process, which keeps common's process-wide statics apart, but it
# doesn't run doc tests, so cargo test runs those. --no-tests=warn lets the run pass while there are no tests yet.
set -eu
features=gui/desktop,cmd/non-wasm,server/server,common/desktop,common/server
cargo nextest run --workspace --locked --no-default-features --features "$features" --no-fail-fast --no-tests=warn
cargo test --workspace --doc --locked --no-default-features --features "$features"
