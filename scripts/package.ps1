# Builds the release and both downloads into dist\:
#   Karalume-vX.Y.Z-setup.exe      installer (updates an existing install in place)
#   Karalume-vX.Y.Z-portable.zip   portable copy (settings stay next to the exe)
#   SHA256SUMS.txt
# Needs Inno Setup 6 (winget install JRSoftware.InnoSetup).
# -TargetDir builds somewhere other than target\ (e.g. while a copy of
# Karalume runs from target\release and locks the exe).
param([string]$TargetDir = 'target')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
Write-Host "Karalume $version"

cargo build --release --target-dir $TargetDir
if ($LASTEXITCODE) { throw 'cargo build failed' }
$exeDir = (Resolve-Path (Join-Path $TargetDir 'release')).Path

$dist = Join-Path $root 'dist'
Remove-Item $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $dist | Out-Null

# Installer
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found: winget install JRSoftware.InnoSetup' }
& $iscc /Q "/DAppVersion=$version" "/DExeDir=$exeDir" installer\karalume.iss
if ($LASTEXITCODE) { throw 'ISCC failed' }

# Portable zip: the marker file switches Karalume to portable mode.
$stage = Join-Path $dist 'Karalume'
New-Item -ItemType Directory $stage | Out-Null
Copy-Item (Join-Path $exeDir 'karalume.exe'), LICENSE, THIRD_PARTY_NOTICES.md $stage
Copy-Item installer\portable.txt $stage
# Windows' tar.exe writes standard "/" paths; Compress-Archive in PowerShell 5.1 writes "\".
& "$env:SystemRoot\System32\tar.exe" -a -cf (Join-Path $dist "Karalume-v$version-portable.zip") -C $dist Karalume
if ($LASTEXITCODE) { throw 'tar failed' }
Remove-Item $stage -Recurse -Force

Get-ChildItem $dist -File | ForEach-Object {
    "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name
} | Set-Content (Join-Path $dist 'SHA256SUMS.txt') -Encoding ascii
Get-ChildItem $dist | Format-Table Name, Length -AutoSize
