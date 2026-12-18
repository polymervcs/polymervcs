# syntax=docker/dockerfile:1

# Runs every test in the workspace on Linux with packaging/test.sh, and fails the build if any test fails. It exports
# nothing, so build it with `--output type=cacheonly`.
FROM rust:latest
# A new REFRESH value, such as CI's run ID, makes the steps below fetch the latest tools and run the tests again
# instead of reusing cached layers.
ARG REFRESH

# packaging/test.sh runs clippy, which the image leaves out.
RUN rustup component add clippy
RUN apt-get update
# gui links against webkit, as in docker/gui/Dockerfile.
RUN apt-get install -y --no-install-recommends pkg-config libwebkit2gtk-4.1-dev
RUN curl -sSfL "https://github.com/cargo-bins/cargo-binstall/releases/latest/download/cargo-binstall-$(uname -m)-unknown-linux-musl.tgz" \
    | tar -xz -C /usr/local/cargo/bin cargo-binstall
RUN cargo binstall --no-confirm --locked --disable-telemetry cargo-nextest

WORKDIR /app
COPY . .

ARG RELEASE_TESTS
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    packaging/test.sh
