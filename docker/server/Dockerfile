# syntax=docker/dockerfile:1

FROM rust:1-trixie AS builder
ARG DIOXUS_CLI_VERSION=0.7.10
ARG CARGO_BINSTALL_VERSION=1.27.0

RUN apt-get update
RUN apt-get install -y --no-install-recommends musl-tools
RUN rustup target add wasm32-unknown-unknown "$(uname -m)-unknown-linux-musl"
RUN curl -sSfL "https://github.com/cargo-bins/cargo-binstall/releases/download/v${CARGO_BINSTALL_VERSION}/cargo-binstall-$(uname -m)-unknown-linux-musl.tgz" \
    | tar -xz -C /usr/local/cargo/bin cargo-binstall
# dx has to match the project's pinned dioxus version, so install that release instead of the latest.
RUN cargo binstall --no-confirm --locked --disable-telemetry "dioxus-cli@${DIOXUS_CLI_VERSION}"

WORKDIR /app
COPY . .

RUN --mount=type=cache,target=/app/target rm -rf /app/target/dx/pvcsserver/release/web

# Passing @server stops dx from picking the server build's features itself, so they're given here.
# The bundle goes to dist/server, which is where server/Cargo.toml's cargo-deb assets look for it.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    --mount=type=cache,target=/root/.local/share/dioxus \
    dx bundle --web --release --package server --out-dir /app/dist/server @server --target "$(uname -m)-unknown-linux-musl" --no-default-features --features server

# Build with `--target deb --output type=local,dest=<dir>` to get the server .deb.
FROM builder AS deb-builder
ARG CARGO_DEB_VERSION=3.8.0
ARG DEB_REVISION=1
RUN cargo binstall --no-confirm --locked --disable-telemetry "cargo-deb@${CARGO_DEB_VERSION}"
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    cargo deb --package server --no-build --target "$(uname -m)-unknown-linux-musl" \
    --deb-revision "${DEB_REVISION}" --output /deb/

FROM scratch AS deb
COPY --from=deb-builder /deb/ /

# Build with `--target rpm --output type=local,dest=<dir>` to get the server .rpm.
FROM builder AS rpm-builder
ARG CARGO_GENERATE_RPM_VERSION=0.21.1
ARG RPM_RELEASE=1
RUN cargo binstall --no-confirm --locked --disable-telemetry "cargo-generate-rpm@${CARGO_GENERATE_RPM_VERSION}"
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    mkdir /rpm && cargo generate-rpm --package server --target "$(uname -m)-unknown-linux-musl" \
    --set-metadata "release = \"${RPM_RELEASE}\"" --output /rpm/

FROM scratch AS rpm
COPY --from=rpm-builder /rpm/ /

# Build with `--target arch --output type=local,dest=<dir>` to get the server Arch Linux package.
# makepkg won't run as root.
FROM archlinux:base-devel AS arch-builder
RUN useradd --create-home builder
USER builder
WORKDIR /home/builder
COPY Cargo.toml packaging/arch/server/ ./
COPY packaging/linux/ packaging/linux/
COPY --from=builder /app/dist/server/ dist/server/
ARG PKGREL=1
RUN makepkg --nodeps

FROM scratch AS arch
COPY --from=arch-builder /home/builder/*.pkg.tar.zst /

FROM alpine:latest AS runtime
RUN apk add --no-cache ca-certificates

WORKDIR /app
COPY --from=builder /app/dist/server/public/ ./public/
# dx always names the fullstack server binary "server", whatever the bin target is called.
COPY --from=builder /app/dist/server/server ./pvcsserver

# dioxus::serve binds to IP:PORT.
ENV IP=0.0.0.0 PORT=3000
EXPOSE 3000
CMD ["./pvcsserver"]
