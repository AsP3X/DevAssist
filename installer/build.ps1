<#
.SYNOPSIS
  Builds both programs (the window and the terminal app) and both installers.

.DESCRIPTION
  Writes to target\installer:
    devassist-<version>-x64.msi        Windows Installer package (WiX), both programs
    devassist-<version>-setup.exe      setup wizard (Inno Setup), both programs
    devassist-<version>-x64.exe        the plain terminal app; its self-update downloads this
    devassist-gui-<version>-win64.exe  the plain window; its self-update downloads this
    SHA256SUMS.txt                     the SHA-256 of the files above

  The version comes from Cargo.toml. An installer whose tool is missing is
  skipped with a note on how to get the tool; the script then exits with 1.
  installer\check.ps1 checks the result before it is published.

  Tools:
    WiX Toolset 4 or 5    dotnet tool install --global wix --version 5.0.2
    Inno Setup 6.3+       winget install JRSoftware.InnoSetup

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File installer\build.ps1
#>
[CmdletBinding()]
param(
    # Use the executables that are already in target\release.
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$manifest = Get-Content (Join-Path $root 'Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw 'Cargo.toml has no version.'
}
$version = $Matches[1]
$exe = Join-Path $root 'target\release\devassist.exe'
$gui = Join-Path $root 'target\release\devassist-gui.exe'
$icon = Join-Path $PSScriptRoot 'devassist.ico'
$out = Join-Path $root 'target\installer'

if (-not $SkipBuild) {
    Write-Host "Building devassist and devassist-gui $version (release)"
    cargo build --release --locked -p devassist -p devassist-gui
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
}
# A release without one of the two would break the self-update of every
# installed copy, so both are required.
foreach ($program in @($exe, $gui)) {
    if (-not (Test-Path $program)) { throw "$program is missing. Run without -SkipBuild." }
}
New-Item -ItemType Directory -Force $out | Out-Null
# Files of other versions would end up in a release. Start clean.
Get-ChildItem $out -File | Remove-Item -Force

$missing = @()

# ---- MSI
$wix = Get-Command wix -ErrorAction SilentlyContinue
if ($wix) {
    $msi = Join-Path $out "devassist-$version-x64.msi"
    Write-Host "Building $msi"
    & $wix.Source build (Join-Path $PSScriptRoot 'devassist.wxs') `
        -arch x64 -pdbtype none -d "Version=$version" -d "ExePath=$exe" `
        -d "GuiPath=$gui" -d "IconPath=$icon" -o $msi
    if ($LASTEXITCODE -ne 0) { throw 'wix build failed.' }
} else {
    $missing += 'MSI skipped: the WiX Toolset is not installed. Get it with: dotnet tool install --global wix --version 5.0.2'
}

# ---- setup.exe
$iscc = Get-Command ISCC -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -First 1
if (-not $iscc) {
    $iscc = @(
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if ($iscc) {
    Write-Host "Building the setup wizard with $iscc"
    & $iscc /Qp "/DAppVersion=$version" "/DExePath=$exe" "/DGuiPath=$gui" "/DIconPath=$icon" `
        (Join-Path $PSScriptRoot 'devassist.iss')
    if ($LASTEXITCODE -ne 0) { throw 'ISCC failed.' }
} else {
    $missing += 'setup.exe skipped: Inno Setup is not installed. Get it with: winget install JRSoftware.InnoSetup'
}

# ---- the plain programs
# For people who want no installer, and what self-update downloads. The names
# are fixed by crates/devassist-core/src/update.rs and must not change. The
# terminal app's ends in -x64.exe. The window's must not: a terminal app of
# 0.7.0 or older takes the first file whose name ends so.
Copy-Item $exe (Join-Path $out "devassist-$version-x64.exe") -Force
Copy-Item $gui (Join-Path $out "devassist-gui-$version-win64.exe") -Force

# ---- checksums
# One "<sha256>  <name>" line per file, with LF endings, as sha256sum writes
# them. Self-update checks its download against this list.
$lines = Get-ChildItem $out -File |
    Where-Object { $_.Name -ne 'SHA256SUMS.txt' } |
    Sort-Object Name |
    ForEach-Object { '{0}  {1}' -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name }
[IO.File]::WriteAllText((Join-Path $out 'SHA256SUMS.txt'), (($lines -join "`n") + "`n"))

Write-Host ''
Get-ChildItem $out -File | ForEach-Object {
    Write-Host ('{0,-48} {1,8:N0} KB' -f $_.Name, ($_.Length / 1KB))
}
if ($missing.Count -gt 0) {
    Write-Host ''
    $missing | ForEach-Object { Write-Warning $_ }
    exit 1
}
