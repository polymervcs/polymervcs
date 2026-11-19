# syntax=docker/dockerfile:1

# Cross-compiles the Windows x64 apps and builds their NSIS installers. cargo-xwin downloads Microsoft's MSVC CRT and
# Windows SDK, accepting their licence.
FROM rust:1-trixie AS toolchain
ARG DIOXUS_CLI_VERSION=0.7.10
ARG CARGO_BINSTALL_VERSION=1.27.0
ARG CARGO_XWIN_VERSION=0.23.1
ARG JSIGN_VERSION=7.6
ARG JSIGN_SHA256=0fef4c11fde986d04134bd59d9bb241226170c84fd14c5285811ca27ee0c6dbc
# The author's own upload of SimpleSC 1.30, which includes its source.
ARG SIMPLESC_URL=https://nsis.sourceforge.io/mediawiki/images/e/ef/NSIS_Simple_Service_Plugin_Unicode_1.30.zip
ARG SIMPLESC_SHA256=58a58f257fc5906e3a0215f67ae7a72f468a8d7d7d3019065423eb704fbfaf66

RUN apt-get update
RUN apt-get install -y --no-install-recommends clang lld llvm cmake ninja-build nasm nsis unzip default-jre-headless
RUN rustup target add wasm32-unknown-unknown x86_64-pc-windows-msvc
RUN curl -sSfL "https://github.com/cargo-bins/cargo-binstall/releases/download/v${CARGO_BINSTALL_VERSION}/cargo-binstall-$(uname -m)-unknown-linux-musl.tgz" \
    | tar -xz -C /usr/local/cargo/bin cargo-binstall
# dx has to match the project's pinned dioxus version, so install that release instead of the latest.
RUN cargo binstall --no-confirm --locked --disable-telemetry "dioxus-cli@${DIOXUS_CLI_VERSION}" "cargo-xwin@${CARGO_XWIN_VERSION}"
RUN cargo xwin cache xwin
# Build scripts run rc.exe when targeting MSVC: turso_sdk_kit's finds it on PATH, and winres (shawl's) looks in /
# when it isn't running on Windows.
RUN ln -s /usr/bin/llvm-rc /usr/local/bin/rc.exe
RUN ln -s /usr/bin/llvm-rc /rc.exe
RUN curl -sSfL -o /tmp/jsign.deb "https://github.com/ebourg/jsign/releases/download/${JSIGN_VERSION}/jsign_${JSIGN_VERSION}_all.deb"
RUN echo "${JSIGN_SHA256}  /tmp/jsign.deb" | sha256sum -c -
RUN apt-get install -y --no-install-recommends /tmp/jsign.deb
RUN curl -sSfL -o /tmp/simplesc.zip "${SIMPLESC_URL}"
RUN echo "${SIMPLESC_SHA256}  /tmp/simplesc.zip" | sha256sum -c -
RUN unzip -j -d /usr/share/nsis/Plugins/x86-unicode /tmp/simplesc.zip SimpleSC.dll
RUN unzip -j -d /usr/share/doc/simplesc /tmp/simplesc.zip License.txt
WORKDIR /app

# shawl runs the server as a Windows service.
FROM toolchain AS shawl
ARG SHAWL_VERSION=1.9.0
COPY .cargo/ .cargo/
COPY packaging/windows/build.sh packaging/windows/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    packaging/windows/build.sh shawl

# Microsoft's WebView2 Runtime bootstrapper, which the client's setup runs when the runtime is missing. It always
# installs the latest runtime, so pinning it doesn't pin the runtime.
FROM toolchain AS webview2
ARG WEBVIEW2_BOOTSTRAPPER_URL=https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/068be74d-a831-494f-8f57-c173756d5a33/MicrosoftEdgeWebview2Setup.exe
ARG WEBVIEW2_BOOTSTRAPPER_SHA256=cf2f2445fef0c5c14e372045f84998771eeb8bb01d59be4afd00692fa160082e
RUN curl -sSfL --create-dirs -o /webview2/MicrosoftEdgeWebview2Setup.exe "${WEBVIEW2_BOOTSTRAPPER_URL}"
RUN echo "${WEBVIEW2_BOOTSTRAPPER_SHA256}  /webview2/MicrosoftEdgeWebview2Setup.exe" | sha256sum -c -

FROM toolchain AS builder
COPY . .

FROM builder AS server-build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,id=windows-target,target=/app/target \
    --mount=type=cache,target=/root/.local/share/dioxus \
    packaging/windows/build.sh server

FROM builder AS client-build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,id=windows-target,target=/app/target \
    --mount=type=cache,target=/root/.local/share/dioxus \
    packaging/windows/build.sh client

# The stages below sign with Azure Artifact Signing when given the AZURE_TENANT_ID, AZURE_CLIENT_ID and
# AZURE_CLIENT_SECRET secrets, and otherwise leave everything unsigned unless REQUIRE_SIGNING=1. BuildKit leaves
# secrets out of its cache keys, so pass REQUIRE_SIGNING=1 whenever signing, or an unsigned cached build gets reused.

# Setup unpacks NSIS's plugin DLLs to a temp folder, where Smart App Control can block unsigned ones. They only change
# with the toolchain, so this stage stays cached and they're signed once.
FROM toolchain AS nsis
ARG REQUIRE_SIGNING=0
ARG AZURE_SIGNING_ENDPOINT
ARG AZURE_SIGNING_ACCOUNT
ARG AZURE_SIGNING_PROFILE
COPY packaging/windows/sign.sh packaging/windows/
RUN --mount=type=secret,id=AZURE_TENANT_ID,env=AZURE_TENANT_ID \
    --mount=type=secret,id=AZURE_CLIENT_ID,env=AZURE_CLIENT_ID \
    --mount=type=secret,id=AZURE_CLIENT_SECRET,env=AZURE_CLIENT_SECRET \
    packaging/windows/sign.sh "PolymerVCS Setup" /usr/share/nsis/Plugins/x86-unicode/*.dll

FROM nsis AS server-installer-builder
ARG REVISION=1
ARG REQUIRE_SIGNING=0
ARG AZURE_SIGNING_ENDPOINT
ARG AZURE_SIGNING_ACCOUNT
ARG AZURE_SIGNING_PROFILE
COPY Cargo.toml ./
COPY server/assets/favicon.ico server/assets/
COPY packaging/windows/ packaging/windows/
COPY --from=server-build /app/dist/server/ dist/server/
COPY --from=shawl /app/dist/shawl/bin/shawl.exe dist/server/
COPY --from=shawl /app/dist/shawl/LICENSE dist/server/shawl-LICENSE
COPY --from=toolchain /usr/share/doc/simplesc/License.txt dist/server/simplesc-LICENSE
RUN --mount=type=secret,id=AZURE_TENANT_ID,env=AZURE_TENANT_ID \
    --mount=type=secret,id=AZURE_CLIENT_ID,env=AZURE_CLIENT_ID \
    --mount=type=secret,id=AZURE_CLIENT_SECRET,env=AZURE_CLIENT_SECRET \
    packaging/windows/package.sh server

# Build with `--target server-installer --output type=local,dest=<dir>` to get the server installer.
FROM scratch AS server-installer
COPY --from=server-installer-builder /app/dist/installer/ /

FROM nsis AS client-installer-builder
ARG REVISION=1
ARG REQUIRE_SIGNING=0
ARG AZURE_SIGNING_ENDPOINT
ARG AZURE_SIGNING_ACCOUNT
ARG AZURE_SIGNING_PROFILE
COPY Cargo.toml ./
COPY gui/assets/favicon.ico gui/assets/
COPY packaging/windows/ packaging/windows/
COPY --from=client-build /app/dist/client/ dist/client/
# Microsoft signed it, so it isn't signed again.
COPY --from=webview2 /webview2/MicrosoftEdgeWebview2Setup.exe dist/client/
RUN --mount=type=secret,id=AZURE_TENANT_ID,env=AZURE_TENANT_ID \
    --mount=type=secret,id=AZURE_CLIENT_ID,env=AZURE_CLIENT_ID \
    --mount=type=secret,id=AZURE_CLIENT_SECRET,env=AZURE_CLIENT_SECRET \
    packaging/windows/package.sh client

# Build with `--target client-installer --output type=local,dest=<dir>` to get the GUI and CLI installer.
FROM scratch AS client-installer
COPY --from=client-installer-builder /app/dist/installer/ /
