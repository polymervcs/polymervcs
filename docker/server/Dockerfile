# syntax=docker/dockerfile:1

FROM rust:latest AS builder
# A new REFRESH value, such as CI's run ID, makes the steps below fetch the latest tools instead of reusing cached
# layers.
ARG REFRESH

RUN apt-get update
RUN apt-get install -y --no-install-recommends musl-tools
RUN rustup target add wasm32-unknown-unknown "$(uname -m)-unknown-linux-musl"
# --retry-all-errors also retries dropped connections, which --retry alone gives up on, and --max-time makes a stalled
# attempt fail so it's retried instead of hanging. The download goes to a file before tar reads it, so each retry
# starts the file again instead of adding to a partial download.
RUN curl -sSfL --retry 5 --retry-all-errors --max-time 120 -o /tmp/cargo-binstall.tgz \
        "https://github.com/cargo-bins/cargo-binstall/releases/latest/download/cargo-binstall-$(uname -m)-unknown-linux-musl.tgz" \
    && tar -xzf /tmp/cargo-binstall.tgz -C /usr/local/cargo/bin cargo-binstall \
    && rm /tmp/cargo-binstall.tgz

WORKDIR /app
COPY Cargo.lock ./
# dx has to match the project's dioxus version, so install the release that Cargo.lock has instead of the latest.
RUN cargo binstall --no-confirm --locked --disable-telemetry \
    "dioxus-cli@$(awk -F'"' '$0 == "name = \"dioxus\"" { getline; print $2 }' Cargo.lock)"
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
ARG DEB_REVISION=1
RUN cargo binstall --no-confirm --locked --disable-telemetry cargo-deb
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    cargo deb --package server --no-build --target "$(uname -m)-unknown-linux-musl" \
    --deb-revision "${DEB_REVISION}" --output /deb/

FROM scratch AS deb
COPY --from=deb-builder /deb/ /

# Build with `--target rpm --output type=local,dest=<dir>` to get the server .rpm.
FROM builder AS rpm-builder
ARG RPM_RELEASE=1
RUN cargo binstall --no-confirm --locked --disable-telemetry cargo-generate-rpm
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
ARG REFRESH
RUN apk add --no-cache ca-certificates

WORKDIR /app
COPY --from=builder /app/dist/server/public/ ./public/
# dx always names the fullstack server binary "server", whatever the bin target is called.
COPY --from=builder /app/dist/server/server ./pvcsserver

EXPOSE 3000
EXPOSE 443
EXPOSE 443/udp
CMD ["./pvcsserver"]
