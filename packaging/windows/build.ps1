<#
.SYNOPSIS
  Build Windows release binaries (adm-desktop, adm-daemon, adm-native-host),
  NSIS installer (supporting `/S` silent unattended install), and Portable Mode ZIP.

.EXAMPLE
  .\packaging\windows\build.ps1
  .\packaging\windows\build.ps1 -Version 0.2.0 -OutDir dist\windows
  .\packaging\windows\build.ps1 -SkipBuild -NoInstaller
#>
[CmdletBinding()]
param(
    [string]$Version = "",
    [string]$OutDir = "",
    [string]$Arch = "x64",
    [switch]$SkipBuild,
    [switch]$NoInstaller,
    [switch]$NoPortableZip
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path

if ([string]::IsNullOrWhiteSpace($Version)) {
    $CargoToml = Get-Content (Join-Path $RepoRoot "Cargo.toml") -Raw
    if ($CargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
        $Version = $Matches[1]
    } else {
        $Version = "0.1.0"
    }
}
$Version = $Version.TrimStart('v', 'V')

if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $RepoRoot "target\dist\windows"
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

if (-not $SkipBuild) {
    Write-Host "[ADM] Building Windows release binaries (adm-desktop, adm-daemon, adm-native-host)..."
    Push-Location $RepoRoot
    try {
        cargo build --release -p adm-desktop -p adm-daemon -p adm-native-host
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
}

$BinDir = Join-Path $RepoRoot "target\release"
$RequiredBins = @("adm-desktop.exe", "adm-daemon.exe", "adm-native-host.exe")
foreach ($bin in $RequiredBins) {
    $full = Join-Path $BinDir $bin
    if (-not (Test-Path $full)) {
        throw "Missing required release binary: $full"
    }
}

if (-not $NoInstaller) {
    $DefaultNsis = "C:\Program Files (x86)\NSIS\makensis.exe"
    # `choco install nsis` in a previous workflow step does not refresh PATH for this
    # process, so fall back to the default install location instead of trusting PATH.
    $MakensisPath = $null
    $MakensisCommand = Get-Command makensis -ErrorAction SilentlyContinue
    if ($null -ne $MakensisCommand) {
        $MakensisPath = $MakensisCommand.Path
    }
    if ([string]::IsNullOrWhiteSpace($MakensisPath) -and (Test-Path $DefaultNsis)) {
        $MakensisPath = $DefaultNsis
    }
    if ([string]::IsNullOrWhiteSpace($MakensisPath)) {
        throw "NSIS (makensis.exe) not found. Install via 'choco install nsis' or 'winget install NSIS.NSIS'."
    }

    $SetupExe = Join-Path $OutDir "ADM-$Version-windows-$Arch-setup.exe"
    $NsiScript = Join-Path $PSScriptRoot "installer.nsi"
    $IconPath = Join-Path $RepoRoot "packaging\icons\adm.ico"
    $LicensePath = Join-Path $RepoRoot "LICENSE"

    Write-Host "[ADM] Packaging NSIS installer (with /S silent install support) -> $SetupExe"
    & $MakensisPath `
        "/DAPP_VERSION=$Version" `
        "/DBIN_DIR=$BinDir" `
        "/DICON_FILE=$IconPath" `
        "/DLICENSE_FILE=$LicensePath" `
        "/DOUT_FILE=$SetupExe" `
        $NsiScript
    if ($LASTEXITCODE -ne 0) {
        throw "makensis failed with exit code $LASTEXITCODE"
    }
    Write-Host "[ADM] Created NSIS installer: $SetupExe"
    Write-Host "      Silent install test: `"$SetupExe`" /S"
}

if (-not $NoPortableZip) {
    $StageDir = Join-Path $OutDir "ADM-$Version-windows-$Arch-portable"
    $ZipPath = Join-Path $OutDir "ADM-$Version-windows-$Arch-portable.zip"
    if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
    if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
    New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

    foreach ($bin in $RequiredBins) {
        Copy-Item (Join-Path $BinDir $bin) (Join-Path $StageDir $bin)
    }
    Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $StageDir "LICENSE")
    New-Item -ItemType File -Force -Path (Join-Path $StageDir "portable.flag") | Out-Null

    Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal
    Remove-Item -Recurse -Force $StageDir
    Write-Host "[ADM] Created Portable ZIP: $ZipPath"
}

# Optional WiX Toolset MSI note:
# Enterprise deployments requiring MSI can additionally run `dx bundle --platform desktop --package-types msi`
# using `crates/adm-desktop/Dioxus.toml` (with adm-daemon.exe & adm-native-host.exe bundled alongside).
Write-Host "[ADM] Windows packaging complete."
