# syntax=docker/dockerfile:1

# Builds the pvcs command-line client's Linux packages. It's a static musl binary, so they install on any distro.
FROM rust:latest AS builder
# A new REFRESH value, such as CI's run ID, makes the steps below fetch the latest tools instead of reusing cached
# layers.
ARG REFRESH

RUN apt-get update
RUN apt-get install -y --no-install-recommends musl-tools
RUN rustup target add "$(uname -m)-unknown-linux-musl"
# --retry-all-errors also retries dropped connections, which --retry alone gives up on, and --max-time makes a stalled
# attempt fail so it's retried instead of hanging. The download goes to a file before tar reads it, so each retry
# starts the file again instead of adding to a partial download.
RUN curl -sSfL --retry 5 --retry-all-errors --max-time 120 -o /tmp/cargo-binstall.tgz \
        "https://github.com/cargo-bins/cargo-binstall/releases/latest/download/cargo-binstall-$(uname -m)-unknown-linux-musl.tgz" \
    && tar -xzf /tmp/cargo-binstall.tgz -C /usr/local/cargo/bin cargo-binstall \
    && rm /tmp/cargo-binstall.tgz
RUN cargo binstall --no-confirm --locked --disable-telemetry cargo-deb cargo-generate-rpm

WORKDIR /app
COPY . .

# target/ is a cache mount, so copy the binary to dist/cmd where cmd/Cargo.toml's package assets look for it.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo build --release --package cmd --target "$(uname -m)-unknown-linux-musl" \
    && mkdir -p /app/dist/cmd \
    && cp "/app/target/$(uname -m)-unknown-linux-musl/release/pvcs" /app/dist/cmd/pvcs

# Build with `--target deb --output type=local,dest=<dir>` to get the cmd .deb.
FROM builder AS deb-builder
ARG DEB_REVISION=1
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    cargo deb --package cmd --no-build --target "$(uname -m)-unknown-linux-musl" \
    --deb-revision "${DEB_REVISION}" --output /deb/

FROM scratch AS deb
COPY --from=deb-builder /deb/ /

# Build with `--target rpm --output type=local,dest=<dir>` to get the cmd .rpm.
FROM builder AS rpm-builder
ARG RPM_RELEASE=1
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    mkdir /rpm && cargo generate-rpm --package cmd --target "$(uname -m)-unknown-linux-musl" \
    --set-metadata "release = \"${RPM_RELEASE}\"" --output /rpm/

FROM scratch AS rpm
COPY --from=rpm-builder /rpm/ /

# Build with `--target arch --output type=local,dest=<dir>` to get the cmd Arch Linux package.
# makepkg won't run as root.
FROM archlinux:base-devel AS arch-builder
RUN useradd --create-home builder
USER builder
WORKDIR /home/builder
COPY Cargo.toml packaging/arch/cmd/ ./
COPY --from=builder /app/dist/cmd/ dist/cmd/
ARG PKGREL=1
RUN makepkg --nodeps

FROM scratch AS arch
COPY --from=arch-builder /home/builder/*.pkg.tar.zst /
