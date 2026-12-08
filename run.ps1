# Launch unfr0zen Theme Studio on Windows PowerShell.
# Uses a local release build if present, otherwise downloads the latest
# prebuilt binary (no Rust required) or builds from source with cargo.
# Usage: .\run.ps1 [theme-name] [--check|--snapshot|--grid ...]
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Built = Join-Path $Root "studio\target\release\unfr0zen-theme-studio.exe"
$Prebuilt = Join-Path $Root "studio\bin\unfr0zen-theme-studio.exe"
$Repo = "Yodie98/unfr0zen-theme-studio"

function Test-SrcNewer([string]$BinPath) {
    $BinTime = (Get-Item $BinPath).LastWriteTimeUtc
    $Newer = Get-ChildItem (Join-Path $Root "studio\src"), (Join-Path $Root "studio\Cargo.toml") -Recurse -File |
        Where-Object { $_.LastWriteTimeUtc -gt $BinTime } |
        Select-Object -First 1
    return [bool]$Newer
}

function Get-Prebuilt {
    $Asset = "unfr0zen-theme-studio-windows-x86_64.zip"
    $Url = "https://github.com/$Repo/releases/latest/download/$Asset"
    $Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("unfr0zen-studio-" + [System.Guid]::NewGuid().ToString("N"))
    try {
        New-Item -ItemType Directory -Force -Path $Tmp | Out-Null
        $Zip = Join-Path $Tmp $Asset
        Write-Host "Downloading prebuilt unfr0zen Theme Studio ($Asset)..."
        Invoke-WebRequest -Uri $Url -OutFile $Zip -UseBasicParsing
        Expand-Archive -Path $Zip -DestinationPath $Tmp -Force
        $Extracted = Join-Path $Tmp "unfr0zen-theme-studio.exe"
        if (Test-Path $Extracted) {
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Prebuilt) | Out-Null
            Move-Item -Path $Extracted -Destination $Prebuilt -Force
            return $true
        }
    } catch {
        return $false
    } finally {
        if (Test-Path $Tmp) { Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue }
    }
    return $false
}

function Invoke-SourceBuild {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Error "Could not download a prebuilt binary and 'cargo' is not installed. Install Rust from https://rustup.rs/ or download a release from https://github.com/$Repo/releases"
        exit 1
    }
    $EngineFile = Join-Path $Root "vendor\unfr0zen\crates\nestlocal-theme\src\engine\theme.rs"
    if (-not (Test-Path $EngineFile)) {
        Write-Host "Initializing vendor/unfr0zen submodule..."
        & git -C $Root submodule update --init --depth 1 vendor/unfr0zen
    }
    & cargo build --release --manifest-path (Join-Path $Root "studio\Cargo.toml")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

if (Test-Path $Built) {
    if ((Test-SrcNewer $Built) -and (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Invoke-SourceBuild
    }
    & $Built @args
    exit $LASTEXITCODE
}

if (Test-Path $Prebuilt) {
    & $Prebuilt @args
    exit $LASTEXITCODE
}

if (Get-Prebuilt) {
    & $Prebuilt @args
    exit $LASTEXITCODE
}

Invoke-SourceBuild
& $Built @args
exit $LASTEXITCODE
