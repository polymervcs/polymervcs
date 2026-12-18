# Builds and signs the Windows installers it's given in one new Windows container made from docker/windows, puts
# them in dist\windows, and deletes the container. Given test, it runs every test in the workspace in the container
# instead (see packaging/test.sh). Run it from the workspace root on the Windows host, with Docker Engine running Windows
# containers.
# Usage: container.ps1 server client (or just one of them), container.ps1 test, or container.ps1 clean to delete
# containers that earlier runs left behind.
# REVISION, REQUIRE_SIGNING, RELEASE_TESTS, the Azure secrets AZURE_TENANT_ID, AZURE_CLIENT_ID and AZURE_CLIENT_SECRET,
# and the AZURE_SIGNING_* variables are passed on to ci.sh from this script's environment. They reach the container only
# through docker exec, so they aren't kept in its config.
param([Parameter(ValueFromRemainingArguments = $true)] [string[]] $Products = @())
$ErrorActionPreference = 'Stop'
# Windows PowerShell's progress bar slows its downloads down a lot.
$ProgressPreference = 'SilentlyContinue'
$prefix = 'polymervcs-ci-'
$image = 'polymervcs-windows-build'
# The cargo registry and the target folder are kept on this volume, which every container gets.
$cacheVolume = 'polymervcs-windows-cache'

function Invoke-Docker {
    # Windows PowerShell can turn whatever docker writes to stderr into errors, so only its exit code is checked.
    $ErrorActionPreference = 'Continue'
    & docker @args
    if ($LASTEXITCODE -ne 0) {
        throw "docker $($args[0]) $($args[1]) failed with exit code $LASTEXITCODE"
    }
}

function Remove-Container([string] $Name) {
    $ErrorActionPreference = 'Continue'
    & docker container rm --force $Name 2>&1 | Out-Null
}

function Remove-Containers {
    foreach ($name in (Invoke-Docker container ls --all --filter "name=$prefix" --format '{{.Names}}')) {
        if ($name.StartsWith($prefix)) {
            Remove-Container $name
        }
    }
}

# Windows PowerShell's Invoke-WebRequest can't retry by itself, so this tries a request up to 6 times whatever the
# error, waiting 1, 2, 4, 8 and then 16 seconds in between, as curl's --retry 5 --retry-all-errors does in
# docker/windows. A request that gets no response for 60 seconds fails and is tried again instead of hanging.
function Invoke-WebRequestWithRetry([string] $Url, [string] $Method = 'Get') {
    $wait = 1
    for ($retriesLeft = 5; ; $retriesLeft--) {
        try {
            return Invoke-WebRequest -UseBasicParsing -TimeoutSec 60 -Method $Method -Uri $Url
        }
        catch {
            if ($retriesLeft -eq 0) {
                throw
            }
            Write-Warning "$Method $Url failed, trying again in $wait seconds: $($_.Exception.Message)"
            Start-Sleep -Seconds $wait
            $wait *= 2
        }
    }
}

# Reads text whatever type the server says it is, since some send it as plain bytes.
function Get-Text([string] $Url) {
    $content = (Invoke-WebRequestWithRetry $Url).Content
    if ($content -is [byte[]]) {
        $content = [Text.Encoding]::UTF8.GetString($content)
    }
    $content.TrimStart([char] 0xFEFF)
}

function Get-Json([string] $Url) {
    Get-Text $Url | ConvertFrom-Json
}

# Gives the address that a link redirects to.
function Resolve-Redirect([string] $Url) {
    (Invoke-WebRequestWithRetry $Url -Method Head).BaseResponse.ResponseUri.AbsoluteUri
}

# Looks up the newest release of each tool in the image, and gives its download and hash as build arguments.
# Microsoft's evergreen downloads have no published hash, so the image checks their signatures instead.
function Get-Tools {
    $tools = [ordered] @{}

    # The installer always installs the newest release; the version only decides when the image is rebuilt.
    $tools.VS_VERSION = (Get-Json https://aka.ms/vs/stable/channel).info.productDisplayVersion

    $git = (Get-Json https://api.github.com/repos/git-for-windows/git/releases/latest).assets |
        Where-Object { $_.name -match '^Git-[\d.]+-64-bit\.exe$' }
    $tools.GIT_URL = $git.browser_download_url
    $tools.GIT_SHA256 = $git.digest -replace '^sha256:'

    # ci.sh installs cargo-nextest with it to run the tests.
    $binstall = (Get-Json https://api.github.com/repos/cargo-bins/cargo-binstall/releases/latest).assets |
        Where-Object { $_.name -eq 'cargo-binstall-x86_64-pc-windows-msvc.zip' }
    $tools.CARGO_BINSTALL_URL = $binstall.browser_download_url
    $tools.CARGO_BINSTALL_SHA256 = $binstall.digest -replace '^sha256:'

    # SourceForge publishes no SHA-256 for NSIS, but winget's manifest for it has one.
    $manifests = 'manifests/n/NSIS/NSIS'
    $nsis = (Get-Json "https://api.github.com/repos/microsoft/winget-pkgs/contents/$manifests").name |
        Where-Object { $_ -match '^\d+(\.\d+)+$' } |
        Sort-Object { [version] $_ } |
        Select-Object -Last 1
    $yaml = "https://raw.githubusercontent.com/microsoft/winget-pkgs/master/$manifests/$nsis/NSIS.NSIS.installer.yaml"
    $manifest = Get-Text $yaml
    $tools.NSIS_URL = [regex]::Match($manifest, '(?m)^\s*InstallerUrl:\s*(\S+)').Groups[1].Value
    $tools.NSIS_SHA256 = [regex]::Match($manifest, '(?m)^\s*InstallerSha256:\s*(\S+)').Groups[1].Value

    # dx has to match the project's dioxus.
    $lock = Get-Content -Raw Cargo.lock
    $dioxus = [regex]::Match($lock, '(?m)^name = "dioxus"\r?\nversion = "([^"]+)"').Groups[1].Value
    $dx = "https://github.com/DioxusLabs/dioxus/releases/download/v$dioxus/dx-x86_64-pc-windows-msvc"
    $tools.DX_URL = "$dx.zip"
    $tools.DX_SHA256 = ((Get-Text "$dx.sha256") -split '\s+')[0]

    $rustup = [regex]::Match((Get-Text https://static.rust-lang.org/rustup/release-stable.toml),
        '(?m)^version = [''"]([^''"]+)').Groups[1].Value
    $rustupInit = "https://static.rust-lang.org/rustup/archive/$rustup/x86_64-pc-windows-msvc/rustup-init.exe"
    $tools.RUSTUP_INIT_URL = $rustupInit
    $tools.RUSTUP_INIT_SHA256 = ((Get-Text "$rustupInit.sha256") -split '\s+')[0]
    $tools.RUST_VERSION = [regex]::Match((Get-Text https://static.rust-lang.org/dist/channel-rust-stable.toml),
        '(?m)^\[pkg\.rust\]\r?\nversion = "(\d+\.\d+\.\d+)').Groups[1].Value

    $nuget = 'https://api.nuget.org/v3-flatcontainer/microsoft.artifactsigning.client'
    $signing = (Get-Json "$nuget/index.json").versions | Where-Object { $_ -notmatch '-' } | Select-Object -Last 1
    $registration = "https://api.nuget.org/v3/registration5-semver1/microsoft.artifactsigning.client/$signing.json"
    $entry = (Get-Json $registration).catalogEntry
    $tools.ARTIFACT_SIGNING_URL = "$nuget/$signing/microsoft.artifactsigning.client.$signing.nupkg"
    $tools.ARTIFACT_SIGNING_SHA512 = -join ([Convert]::FromBase64String((Get-Json $entry).packageHash) |
        ForEach-Object { $_.ToString('x2') })

    $tools.WEBVIEW2_BOOTSTRAPPER_URL = Resolve-Redirect 'https://go.microsoft.com/fwlink/p/?LinkId=2124703'

    # The newest .NET that's out of preview.
    $releaseIndex = 'https://builds.dotnet.microsoft.com/dotnet/release-metadata/releases-index.json'
    $channel = (Get-Json $releaseIndex).'releases-index' |
        Where-Object { $_.'support-phase' -in 'active', 'maintenance' } |
        Sort-Object { [version] $_.'channel-version' } -Descending |
        Select-Object -First 1
    $runtime = ((Get-Json $channel.'releases.json').releases |
        Where-Object { $_.runtime.version -eq $channel.'latest-runtime' } |
        Select-Object -First 1).runtime
    $dotnet = $runtime.files | Where-Object { $_.name -eq 'dotnet-runtime-win-x64.zip' }
    $tools.DOTNET_URL = $dotnet.url
    $tools.DOTNET_SHA512 = $dotnet.hash

    foreach ($name in $tools.Keys) {
        if (-not $tools[$name]) {
            throw "container.ps1: couldn't find $name"
        }
    }
    $tools
}

if ($Products.Count -eq 1 -and $Products[0] -eq 'clean') {
    Remove-Containers
    exit 0
}
if ($Products.Count -eq 0 -or @($Products | Where-Object { $_ -notin 'server', 'client', 'test' }).Count -gt 0) {
    [Console]::Error.WriteLine('usage: container.ps1 server|client|test... or container.ps1 clean')
    exit 2
}

Remove-Containers
$tools = Get-Tools
$buildArgs = foreach ($name in $tools.Keys) {
    Write-Host "$name=$($tools[$name])"
    '--build-arg'
    "$name=$($tools[$name])"
}
# --pull gets the base image again whenever Microsoft updates it. The legacy builder reuses every layer up to the first
# changed instruction or build argument, so this is quick when nothing has a new release.
Invoke-Docker image build --pull --isolation=process --tag $image @buildArgs docker\windows
Invoke-Docker volume create $cacheVolume | Out-Null

$out = Join-Path $PWD.Path 'dist\windows'
if (Test-Path $out) {
    Remove-Item -Recurse -Force $out
}
New-Item -ItemType Directory -Path $out | Out-Null

$name = "${prefix}build"
$passed = 'REVISION', 'REQUIRE_SIGNING', 'RELEASE_TESTS', 'AZURE_TENANT_ID', 'AZURE_CLIENT_ID', 'AZURE_CLIENT_SECRET',
    'AZURE_SIGNING_ENDPOINT', 'AZURE_SIGNING_ACCOUNT', 'AZURE_SIGNING_PROFILE'
# Given just a name, docker exec copies the variable from this environment, and leaves it out if it isn't set.
$envArgs = foreach ($var in $passed) { '--env'; $var }
try {
    # The container only runs ping so that it stays up for docker exec.
    Invoke-Docker container run --detach --isolation=process --name $name `
        --volume "$($PWD.Path):C:\src:ro" `
        --volume "${cacheVolume}:C:\cache" `
        --volume "${out}:C:\out" `
        $image ping -t localhost | Out-Null
    Invoke-Docker container exec @envArgs $name cmd /c C:\src\packaging\windows\ci.cmd @Products
}
finally {
    Remove-Container $name
}
