# syntax=docker/dockerfile:1

# Runs every test in the workspace, and fails the build if any test fails. It exports nothing, so build it with
# `--output type=cacheonly`.
FROM rust:latest
# A new REFRESH value, such as CI's run ID, makes the steps below fetch the latest tools and run the tests again
# instead of reusing cached layers.
ARG REFRESH

RUN apt-get update
# gui links against webkit, as in docker/gui/Dockerfile.
RUN apt-get install -y --no-install-recommends pkg-config libwebkit2gtk-4.1-dev
RUN curl -sSfL "https://github.com/cargo-bins/cargo-binstall/releases/latest/download/cargo-binstall-$(uname -m)-unknown-linux-musl.tgz" \
    | tar -xz -C /usr/local/cargo/bin cargo-binstall
RUN cargo binstall --no-confirm --locked --disable-telemetry cargo-nextest

WORKDIR /app
COPY . .

# The features are every crate's native ones: the desktop client's and the server's, but not the server's wasm client
# (server/web). nextest runs each test in its own process, which keeps common's process-wide statics apart, but it
# doesn't run doc tests, so cargo test runs those. --no-tests=warn lets the run pass while there are no tests yet.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    features=gui/desktop,cmd/non-wasm,server/server,common/desktop,common/server \
    && cargo nextest run --workspace --locked --no-default-features --features "$features" \
        --no-fail-fast --no-tests=warn \
    && cargo test --workspace --doc --locked --no-default-features --features "$features"
