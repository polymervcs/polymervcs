# syntax=docker/dockerfile:1

FROM rust:1-trixie AS builder
ARG DIOXUS_CLI_VERSION=0.7.10

RUN apt-get update
RUN apt-get install -y --no-install-recommends musl-tools
RUN rustup target add wasm32-unknown-unknown "$(uname -m)-unknown-linux-musl"
# dx has to match the project's pinned dioxus version, so install that release instead of the latest.
RUN curl -sSL https://dioxus.dev/install.sh | bash -s -- "v${DIOXUS_CLI_VERSION}"

WORKDIR /app
COPY . .

RUN --mount=type=cache,target=/app/target rm -rf /app/target/dx/server/release/web

# Passing @server stops dx from picking the server build's features itself, so they're given here.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    --mount=type=cache,target=/root/.local/share/dioxus \
    dx bundle --web --release --package server --out-dir /out @server --target "$(uname -m)-unknown-linux-musl" --no-default-features --features server

FROM alpine:latest AS runtime
RUN apk add --no-cache ca-certificates

WORKDIR /app
COPY --from=builder /out/ ./

# dioxus::serve binds to IP:PORT.
ENV IP=0.0.0.0 PORT=3000
EXPOSE 3000
CMD ["./server"]
