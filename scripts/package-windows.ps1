param(
    [Parameter(Mandatory=$true)][string]$Version,
    [string]$Bin = "target\x86_64-pc-windows-gnu\release\aura.exe",
    [string]$OutDir = "dist"
)
$ErrorActionPreference = "Stop"
$Version = $Version.TrimStart("v")
if ([string]::IsNullOrWhiteSpace($Version)) { throw "version is required" }
if (-not (Test-Path $Bin)) { throw "missing build artifact: $Bin" }

# Verify the PE machine field is x86-64 (0x8664).
$bytes = [System.IO.File]::ReadAllBytes($Bin)
$peOffset = [BitConverter]::ToInt32($bytes, 0x3c)
if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45) { throw "$Bin is not a PE executable" }
$machine = [BitConverter]::ToUInt16($bytes, $peOffset + 4)
if ($machine -ne 0x8664) { throw ("$Bin is not x86-64 (machine=0x{0:X4})" -f $machine) }
$optMagic = [BitConverter]::ToUInt16($bytes, $peOffset + 24)
if ($optMagic -ne 0x20b) { throw ("expected PE32+ optional header, got 0x{0:X4}" -f $optMagic) }
$subsystem = [BitConverter]::ToUInt16($bytes, $peOffset + 24 + 68)
if ($subsystem -ne 2) { throw "expected Windows GUI subsystem (2) so no console flashes, got $subsystem" }

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$stageName = "Aura-$Version-windows-x64"
$stage = Join-Path $OutDir $stageName
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item $Bin (Join-Path $stage "aura.exe")
if (Test-Path "LICENSE") { Copy-Item "LICENSE" (Join-Path $stage "LICENSE") }

# MinGW runtime DLLs (harmless if rustc already linked them statically).
$mingwCandidates = @()
if ($env:MINGW_BIN) { $mingwCandidates += $env:MINGW_BIN }
$mingwCandidates += @("C:\msys64\mingw64\bin", "C:\msys64\ucrt64\bin", "C:\ProgramData\chocolatey\lib\mingw\tools\install\mingw64\bin")
foreach ($dir in $mingwCandidates) {
    if (Test-Path $dir) {
        foreach ($dll in @("libgcc_s_seh-1.dll", "libwinpthread-1.dll", "libstdc++-6.dll")) {
            $src = Join-Path $dir $dll
            if (Test-Path $src) { Copy-Item $src $stage -Force }
        }
        break
    }
}

$readme = @"
Aura $Version - Windows x64 (portable)
=====================================
Run aura.exe from this folder. No installer is required.
Profile data is stored in %APPDATA%\aura unless you pass --data-dir or --private.

This build is unsigned (no Authenticode certificate yet). Windows SmartScreen may
show a warning on first launch; choose More info -> Run anyway if you trust this
GitHub release and verify the SHA-256 checksum in checksums-windows-x64.txt.

Command line:
  aura.exe [TARGET]
  aura.exe --private
  aura.exe --data-dir DIR
  aura.exe --version
"@
Set-Content -Path (Join-Path $stage "README.txt") -Value $readme -Encoding ASCII

$zip = Join-Path $OutDir "aura-$Version-windows-x64.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path $stage -DestinationPath $zip -CompressionLevel Optimal

$hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
$sumFile = Join-Path $OutDir "checksums-windows-x64.txt"
Set-Content -Path $sumFile -Value "$hash *aura-$Version-windows-x64.zip" -Encoding ASCII

Write-Host "packaged:"
Get-Item $zip, $sumFile | Format-Table Name, Length
Get-Content $sumFile
