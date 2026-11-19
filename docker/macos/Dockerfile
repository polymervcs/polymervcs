# syntax=docker/dockerfile:1

# Cross-compiles the macOS apps as universal (arm64 and x86_64) binaries with osxcross, and builds their .pkg
# installers. The macOS SDK comes from joseluisq/macosx-sdks and is under Apple's Xcode and SDK licence.
# The apps, and the installers, need at least this macOS version.
ARG MACOS_DEPLOYMENT_TARGET=11.0

FROM rust:1-trixie AS base
RUN apt-get update
RUN apt-get install -y --no-install-recommends clang lld llvm cmake patch xz-utils bzip2 cpio xar icoutils icnsutils
# osxcross runs LLVM tools such as ld64.lld, llvm-lipo and llvm-otool, which Debian puts on PATH only with a version
# suffix.
RUN ln -s "$(llvm-config --bindir)"/* /usr/local/bin/

FROM base AS osxcross
ARG OSXCROSS_COMMIT=5df928d342b9bd9df81b98728e6a36d791fabeed
ARG MACOS_SDK_VERSION=26.1
ARG MACOS_SDK_SHA256=beee7212d265a6d2867d0236cc069314b38d5fb3486a6515734e76fa210c784c
ARG MACOS_DEPLOYMENT_TARGET
RUN git clone https://github.com/tpoechtrager/osxcross.git /src/osxcross
WORKDIR /src/osxcross
RUN git checkout "${OSXCROSS_COMMIT}"
RUN curl -sSfL -o "tarballs/MacOSX${MACOS_SDK_VERSION}.sdk.tar.xz" \
    "https://github.com/joseluisq/macosx-sdks/releases/download/${MACOS_SDK_VERSION}/MacOSX${MACOS_SDK_VERSION}.sdk.tar.xz"
RUN echo "${MACOS_SDK_SHA256}  tarballs/MacOSX${MACOS_SDK_VERSION}.sdk.tar.xz" | sha256sum -c -
RUN UNATTENDED=1 BUILD_FLAVOR=llvm TARGET_DIR=/opt/osxcross ENABLE_ARCHS="arm64 x86_64" \
    DEFAULT_DEPLOYMENT_TARGET="${MACOS_DEPLOYMENT_TARGET}" ./build.sh

# mkbom writes the Bom file each component package in a .pkg needs.
FROM base AS bomutils
ARG BOMUTILS_COMMIT=c247002e2f49878bab32dd0fcf805810ae0992cb
RUN git clone https://github.com/hogliux/bomutils.git /src/bomutils
WORKDIR /src/bomutils
RUN git checkout "${BOMUTILS_COMMIT}"
RUN make PREFIX=/opt/bomutils install

FROM base AS toolchain
ARG DIOXUS_CLI_VERSION=0.7.10
ARG CARGO_BINSTALL_VERSION=1.27.0
# rcodesign's release. Stages built from this one see these args as environment variables, and rcodesign would read
# RCODESIGN_* ones as its settings.
ARG APPLE_CODESIGN_VERSION=0.29.0
ARG APPLE_CODESIGN_SHA256=dbe85cedd8ee4217b64e9a0e4c2aef92ab8bcaaa41f20bde99781ff02e600002
ARG MACOS_DEPLOYMENT_TARGET
RUN rustup target add wasm32-unknown-unknown aarch64-apple-darwin x86_64-apple-darwin
RUN curl -sSfL "https://github.com/cargo-bins/cargo-binstall/releases/download/v${CARGO_BINSTALL_VERSION}/cargo-binstall-$(uname -m)-unknown-linux-musl.tgz" \
    | tar -xz -C /usr/local/cargo/bin cargo-binstall
# dx has to match the project's pinned dioxus version, so install that release instead of the latest.
RUN cargo binstall --no-confirm --locked --disable-telemetry "dioxus-cli@${DIOXUS_CLI_VERSION}"
RUN curl -sSfL -o /tmp/rcodesign.tar.gz \
    "https://github.com/indygreg/apple-platform-rs/releases/download/apple-codesign%2F${APPLE_CODESIGN_VERSION}/apple-codesign-${APPLE_CODESIGN_VERSION}-x86_64-unknown-linux-musl.tar.gz"
RUN echo "${APPLE_CODESIGN_SHA256}  /tmp/rcodesign.tar.gz" | sha256sum -c -
RUN tar -xzf /tmp/rcodesign.tar.gz -C /usr/local/bin --strip-components=1 \
    "apple-codesign-${APPLE_CODESIGN_VERSION}-x86_64-unknown-linux-musl/rcodesign"
COPY --from=osxcross /opt/osxcross/ /opt/osxcross/
COPY --from=bomutils /opt/bomutils/bin/mkbom /usr/local/bin/
COPY packaging/macos/codesign /usr/local/bin/
ENV PATH="/opt/osxcross/bin:${PATH}"
ENV MACOSX_DEPLOYMENT_TARGET="${MACOS_DEPLOYMENT_TARGET}"
WORKDIR /app

FROM toolchain AS builder
COPY . .

FROM builder AS server-build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,id=macos-target,target=/app/target \
    --mount=type=cache,target=/root/.local/share/dioxus \
    packaging/macos/build.sh server

FROM builder AS client-build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,id=macos-target,target=/app/target \
    --mount=type=cache,target=/root/.local/share/dioxus \
    packaging/macos/build.sh client

# The stages below sign with the Developer ID certificates in the APPLE_APPLICATION_P12 and APPLE_INSTALLER_P12
# secrets, and notarize with the App Store Connect API key in APPLE_NOTARY_API_KEY. Without them, code is signed ad hoc
# and the installer is left unsigned, unless REQUIRE_SIGNING=1. BuildKit leaves secrets out of its cache keys, so pass
# REQUIRE_SIGNING=1 whenever signing, or an unsigned cached build gets reused.
FROM toolchain AS server-installer-builder
ARG REVISION=1
ARG REQUIRE_SIGNING=0
COPY Cargo.toml ./
COPY packaging/macos/ packaging/macos/
COPY --from=server-build /app/dist/server/ dist/server/
RUN --mount=type=secret,id=APPLE_APPLICATION_P12,env=APPLE_APPLICATION_P12 \
    --mount=type=secret,id=APPLE_APPLICATION_P12_PASSWORD,env=APPLE_APPLICATION_P12_PASSWORD \
    --mount=type=secret,id=APPLE_INSTALLER_P12,env=APPLE_INSTALLER_P12 \
    --mount=type=secret,id=APPLE_INSTALLER_P12_PASSWORD,env=APPLE_INSTALLER_P12_PASSWORD \
    --mount=type=secret,id=APPLE_NOTARY_API_KEY,env=APPLE_NOTARY_API_KEY \
    packaging/macos/package.sh server

# Build with `--target server-installer --output type=local,dest=<dir>` to get the server installer.
FROM scratch AS server-installer
COPY --from=server-installer-builder /app/dist/installer/ /

FROM toolchain AS client-installer-builder
ARG REVISION=1
ARG REQUIRE_SIGNING=0
COPY Cargo.toml ./
COPY gui/assets/favicon.ico gui/assets/
COPY packaging/macos/ packaging/macos/
COPY --from=client-build /app/dist/client/ dist/client/
RUN --mount=type=secret,id=APPLE_APPLICATION_P12,env=APPLE_APPLICATION_P12 \
    --mount=type=secret,id=APPLE_APPLICATION_P12_PASSWORD,env=APPLE_APPLICATION_P12_PASSWORD \
    --mount=type=secret,id=APPLE_INSTALLER_P12,env=APPLE_INSTALLER_P12 \
    --mount=type=secret,id=APPLE_INSTALLER_P12_PASSWORD,env=APPLE_INSTALLER_P12_PASSWORD \
    --mount=type=secret,id=APPLE_NOTARY_API_KEY,env=APPLE_NOTARY_API_KEY \
    packaging/macos/package.sh client

# Build with `--target client-installer --output type=local,dest=<dir>` to get the GUI and CLI installer.
FROM scratch AS client-installer
COPY --from=client-installer-builder /app/dist/installer/ /
