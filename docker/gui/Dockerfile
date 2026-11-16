# syntax=docker/dockerfile:1

# Builds the desktop GUI's Linux packages. They link against the system's glibc, gtk and webkit, so the packages
# target distros at least as new as this base image.
FROM rust:1-trixie AS builder
ARG DIOXUS_CLI_VERSION=0.7.10
ARG CARGO_BINSTALL_VERSION=1.27.0
ARG CARGO_DEB_VERSION=3.8.0
ARG CARGO_GENERATE_RPM_VERSION=0.21.1

RUN apt-get update
RUN apt-get install -y --no-install-recommends pkg-config libwebkit2gtk-4.1-dev
RUN curl -sSfL "https://github.com/cargo-bins/cargo-binstall/releases/download/v${CARGO_BINSTALL_VERSION}/cargo-binstall-$(uname -m)-unknown-linux-musl.tgz" \
    | tar -xz -C /usr/local/cargo/bin cargo-binstall
# dx has to match the project's pinned dioxus version, so install that release instead of the latest.
RUN cargo binstall --no-confirm --locked --disable-telemetry \
    "dioxus-cli@${DIOXUS_CLI_VERSION}" "cargo-deb@${CARGO_DEB_VERSION}" "cargo-generate-rpm@${CARGO_GENERATE_RPM_VERSION}"

WORKDIR /app
COPY . .

# dx leaves the release app in target/, which is a cache mount, so copy it to dist/gui where gui/Cargo.toml's
# package assets look for it.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    --mount=type=cache,target=/root/.local/share/dioxus \
    rm -rf /app/target/dx/pvcsgui/release/linux/app \
    && dx build --desktop --release --package gui \
    && mkdir -p /app/dist \
    && cp -a /app/target/dx/pvcsgui/release/linux/app /app/dist/gui

# Build with `--target deb --output type=local,dest=<dir>` to get the GUI .deb.
FROM builder AS deb-builder
ARG DEB_REVISION=1
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    cargo deb --package gui --no-build --deb-revision "${DEB_REVISION}" --output /deb/

FROM scratch AS deb
COPY --from=deb-builder /deb/ /

# Build with `--target rpm --output type=local,dest=<dir>` to get the GUI .rpm.
FROM builder AS rpm-builder
ARG RPM_RELEASE=1
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    mkdir /rpm && cargo generate-rpm --package gui --auto-req /app/packaging/rpm/find-requires.sh \
    --set-metadata "release = \"${RPM_RELEASE}\"" --output /rpm/

FROM scratch AS rpm
COPY --from=rpm-builder /rpm/ /

# Build with `--target arch --output type=local,dest=<dir>` to get the GUI Arch Linux package.
# makepkg won't run as root.
FROM archlinux:base-devel AS arch-builder
RUN useradd --create-home builder
USER builder
WORKDIR /home/builder
COPY Cargo.toml packaging/arch/gui/ ./
COPY packaging/linux/ packaging/linux/
COPY --from=builder /app/dist/gui/ dist/gui/
ARG PKGREL=1
RUN makepkg --nodeps

FROM scratch AS arch
COPY --from=arch-builder /home/builder/*.pkg.tar.zst /
