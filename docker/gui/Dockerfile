# syntax=docker/dockerfile:1

# Builds the desktop GUI's Linux packages. They link against the system's glibc, gtk and webkit, so the packages
# target distros at least as new as this base image.
FROM rust:latest AS builder
# A new REFRESH value, such as CI's run ID, makes the steps below fetch the latest tools instead of reusing cached
# layers.
ARG REFRESH

RUN apt-get update
RUN apt-get install -y --no-install-recommends pkg-config libwebkit2gtk-4.1-dev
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
    "dioxus-cli@$(awk -F'"' '$0 == "name = \"dioxus\"" { getline; print $2 }' Cargo.lock)" cargo-deb cargo-generate-rpm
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
