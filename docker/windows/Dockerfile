# escape=`

# The toolchain for building the Windows x64 apps and their NSIS installers natively, in a Windows container on the
# self-hosted Windows runner. packaging/windows/container.ps1 builds it and runs packaging/windows/ci.sh in a container
# made from it. Visual Studio Build Tools are installed under Microsoft's licence.
# Windows builds use the legacy builder, which has no cache or secret mounts, so the build itself happens in ci.sh.
# Build it through container.ps1, which looks up the newest release of each tool and passes its download as build
# arguments. Each ARG is declared just before it's used, so a new release only rebuilds its own steps and the ones after
# them, and the tools that change most often come last.
# Every download retries: --retry-all-errors also retries dropped connections, which --retry alone gives up on, and
# --max-time makes a stalled attempt fail so it's retried instead of hanging. The biggest download, Git's installer, is
# about 70 MB, so 300 seconds allows for a connection as slow as 2 Mbit/s.
FROM mcr.microsoft.com/dotnet/framework/runtime:4.8.1-windowsservercore-ltsc2025

SHELL ["powershell", "-NoLogo", "-NoProfile", "-Command", "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue';"]

ENV RUSTUP_HOME=C:\rustup CARGO_HOME=C:\cargo
RUN New-ItemProperty -Path HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem -Name LongPathsEnabled -Value 1 -PropertyType DWord -Force
# makensis runs sign.sh through cmd, so bash has to be on the system PATH, not just in bash's own.
RUN [Environment]::SetEnvironmentVariable('Path', [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';C:\Git\bin;C:\NSIS;C:\dx;C:\cargo\bin', 'Machine')

# The bootstrapper always installs the newest Build Tools, so VS_VERSION is only there to rebuild this when there's a
# new release. Microsoft publishes no hash for it, so its signature is checked instead.
ARG VS_VERSION
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 --create-dirs -o C:\downloads\vs_buildtools.exe https://aka.ms/vs/stable/vs_buildtools.exe
RUN $s = Get-AuthenticodeSignature C:\downloads\vs_buildtools.exe; if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notlike 'CN=Microsoft Corporation,*') { throw 'vs_buildtools.exe: no valid Microsoft signature' }
# PowerShell doesn't wait for GUI programs such as setup, so each installer goes through Start-Process -Wait.
# 3010 means it installed and wants a restart, which a container doesn't need. The workload's recommended Windows SDK
# brings the SignTool that sign.sh uses.
RUN $p = Start-Process C:\downloads\vs_buildtools.exe -Wait -PassThru -ArgumentList '--quiet --wait --norestart --nocache --installPath C:\BuildTools --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'; if ($p.ExitCode -notin 0, 3010) { throw ('vs_buildtools.exe failed with exit code ' + $p.ExitCode) }

# The hash comes from winget's manifest, since SourceForge publishes only SHA-1 and MD5 ones.
ARG NSIS_URL
ARG NSIS_SHA256
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 -o C:\downloads\nsis.exe $env:NSIS_URL
RUN if ((Get-FileHash C:\downloads\nsis.exe -Algorithm SHA256).Hash -ne $env:NSIS_SHA256) { throw 'nsis.exe: SHA-256 mismatch' }
RUN $p = Start-Process C:\downloads\nsis.exe -Wait -PassThru -ArgumentList '/S /D=C:\NSIS'; if ($p.ExitCode -ne 0) { throw ('NSIS setup failed with exit code ' + $p.ExitCode) }

# The author's own upload of SimpleSC 1.30, which includes its source. It's the last release, so it's pinned here.
ARG SIMPLESC_URL=https://nsis.sourceforge.io/mediawiki/images/e/ef/NSIS_Simple_Service_Plugin_Unicode_1.30.zip
ARG SIMPLESC_SHA256=58a58f257fc5906e3a0215f67ae7a72f468a8d7d7d3019065423eb704fbfaf66
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 -o C:\downloads\simplesc.zip $env:SIMPLESC_URL
RUN if ((Get-FileHash C:\downloads\simplesc.zip -Algorithm SHA256).Hash -ne $env:SIMPLESC_SHA256) { throw 'simplesc.zip: SHA-256 mismatch' }
RUN New-Item -ItemType Directory C:\simplesc
RUN tar.exe -xf C:\downloads\simplesc.zip -C C:\simplesc SimpleSC.dll License.txt
RUN Copy-Item C:\simplesc\SimpleSC.dll C:\NSIS\Plugins\x86-unicode\

# container.ps1 takes dx's version from the project's dioxus in Cargo.lock, since the two have to match.
ARG DX_URL
ARG DX_SHA256
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 -o C:\downloads\dx.zip $env:DX_URL
RUN if ((Get-FileHash C:\downloads\dx.zip -Algorithm SHA256).Hash -ne $env:DX_SHA256) { throw 'dx.zip: SHA-256 mismatch' }
RUN New-Item -ItemType Directory C:\dx
RUN tar.exe -xf C:\downloads\dx.zip -C C:\dx dx.exe

# rustup-init needs the Build Tools above. ci.sh keeps the cargo registry on the cache volume instead of in CARGO_HOME.
ARG RUSTUP_INIT_URL
ARG RUSTUP_INIT_SHA256
ARG RUST_VERSION
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 -o C:\downloads\rustup-init.exe $env:RUSTUP_INIT_URL
RUN if ((Get-FileHash C:\downloads\rustup-init.exe -Algorithm SHA256).Hash -ne $env:RUSTUP_INIT_SHA256) { throw 'rustup-init.exe: SHA-256 mismatch' }
RUN C:\downloads\rustup-init.exe -y --no-modify-path --profile minimal --default-toolchain $env:RUST_VERSION --target wasm32-unknown-unknown --component llvm-tools --component clippy

# Git for Windows provides the bash that runs ci.sh and the other packaging scripts.
ARG GIT_URL
ARG GIT_SHA256
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 -o C:\downloads\git.exe $env:GIT_URL
RUN if ((Get-FileHash C:\downloads\git.exe -Algorithm SHA256).Hash -ne $env:GIT_SHA256) { throw 'git.exe: SHA-256 mismatch' }
RUN $p = Start-Process C:\downloads\git.exe -Wait -PassThru -ArgumentList '/VERYSILENT /NORESTART /NOCANCEL /SP- /SUPPRESSMSGBOXES /DIR=C:\Git'; if ($p.ExitCode -ne 0) { throw ('Git setup failed with exit code ' + $p.ExitCode) }

# Microsoft's Artifact Signing dlib, which SignTool loads to sign through Azure. It carries its own Visual C++ runtime,
# and runs on .NET 10 or any later .NET, which is installed below.
ARG ARTIFACT_SIGNING_URL
ARG ARTIFACT_SIGNING_SHA512
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 -o C:\downloads\artifactsigning.zip $env:ARTIFACT_SIGNING_URL
RUN if ((Get-FileHash C:\downloads\artifactsigning.zip -Algorithm SHA512).Hash -ne $env:ARTIFACT_SIGNING_SHA512) { throw 'artifactsigning.zip: SHA-512 mismatch' }
RUN New-Item -ItemType Directory C:\ArtifactSigning
RUN tar.exe -xf C:\downloads\artifactsigning.zip -C C:\ArtifactSigning

# Microsoft's WebView2 Runtime bootstrapper, which the client's setup runs when the runtime is missing. It always
# installs the newest runtime. Microsoft publishes no hash for it, so its signature is checked instead.
ARG WEBVIEW2_BOOTSTRAPPER_URL
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 --create-dirs -o C:\webview2\MicrosoftEdgeWebview2Setup.exe $env:WEBVIEW2_BOOTSTRAPPER_URL
RUN $s = Get-AuthenticodeSignature C:\webview2\MicrosoftEdgeWebview2Setup.exe; if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notlike 'CN=Microsoft Corporation,*') { throw 'MicrosoftEdgeWebview2Setup.exe: no valid Microsoft signature' }

# The dlib looks for .NET in its default folder.
ARG DOTNET_URL
ARG DOTNET_SHA512
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 -o C:\downloads\dotnet.zip $env:DOTNET_URL
RUN if ((Get-FileHash C:\downloads\dotnet.zip -Algorithm SHA512).Hash -ne $env:DOTNET_SHA512) { throw 'dotnet.zip: SHA-512 mismatch' }
RUN New-Item -ItemType Directory 'C:\Program Files\dotnet'
RUN tar.exe -xf C:\downloads\dotnet.zip -C 'C:\Program Files\dotnet'

# cargo-binstall, which ci.sh uses to install cargo-nextest when it runs the tests. It goes with rustup's tools in
# C:\cargo\bin, which is on PATH.
ARG CARGO_BINSTALL_URL
ARG CARGO_BINSTALL_SHA256
RUN curl.exe -sSfL --retry 5 --retry-all-errors --max-time 300 -o C:\downloads\cargo-binstall.zip $env:CARGO_BINSTALL_URL
RUN if ((Get-FileHash C:\downloads\cargo-binstall.zip -Algorithm SHA256).Hash -ne $env:CARGO_BINSTALL_SHA256) { throw 'cargo-binstall.zip: SHA-256 mismatch' }
RUN tar.exe -xf C:\downloads\cargo-binstall.zip -C C:\cargo\bin cargo-binstall.exe
