# Build (if needed) and launch unfr0zen Theme Studio on Windows PowerShell.
# Usage: .\run.ps1 [theme-name] [--check|--snapshot|--grid ...]
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Bin = Join-Path $Root "studio\target\release\unfr0zen-theme-studio.exe"
$EngineFile = Join-Path $Root "vendor\unfr0zen\crates\nestlocal-theme\src\engine\theme.rs"

if (-not (Test-Path $EngineFile)) {
    Write-Host "Initializing vendor/unfr0zen submodule..."
    & git -C $Root submodule update --init --depth 1 vendor/unfr0zen
}

$NeedsBuild = -not (Test-Path $Bin)
if (-not $NeedsBuild) {
    $BinTime = (Get-Item $Bin).LastWriteTimeUtc
    $Newer = Get-ChildItem (Join-Path $Root "studio\src"), (Join-Path $Root "studio\Cargo.toml") -Recurse -File |
        Where-Object { $_.LastWriteTimeUtc -gt $BinTime } |
        Select-Object -First 1
    if ($Newer) { $NeedsBuild = $true }
}

if ($NeedsBuild) {
    & cargo build --release --manifest-path (Join-Path $Root "studio\Cargo.toml")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

& $Bin @args
exit $LASTEXITCODE
