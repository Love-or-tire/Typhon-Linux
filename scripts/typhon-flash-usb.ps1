# Typhon Linux — Automated Manifest-Driven Download & Bootable USB Creator (Windows PowerShell)
# SPDX-License-Identifier: MIT · Copyright (c) 2026 Love-or-tire

$ErrorActionPreference = "Stop"

$Repo = "Love-or-tire/Typhon-Linux"
$ManifestUrl = "https://raw.githubusercontent.com/$Repo/main/manifest.json"

Write-Host "============================================================" -ForegroundColor Cyan
Write-Host "  Typhon Linux — Minimal Immutable ISO & USB Creator" -ForegroundColor Cyan
Write-Host "============================================================" -ForegroundColor Cyan

# Self-elevate for raw PhysicalDrive access
$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "Requesting Administrator privileges to write bootable USB..." -ForegroundColor Yellow
    Start-Process powershell -Verb RunAs -ArgumentList "-ExecutionPolicy Bypass -File `"$PSCommandPath`""
    exit 0
}

try {
    $manifest = Invoke-RestMethod -Uri $ManifestUrl -UseBasicParsing
    $Version = $manifest.latest_version
    $IsoFile = $manifest.iso.file
    $ExpectedSha256 = $manifest.iso.sha256.ToLower()
    $R2Mirror = $manifest.downloads.single_file_mirror
    $Parts = @($manifest.iso.parts)
} catch {
    $Version = "1.0.0"
    $IsoFile = "typhon-1.0.0-amd64.iso"
    $ExpectedSha256 = "c26d1536592274594a95882cdafe9656410e56410e567fd25f1e85829493e8595e4677"
    $ExpectedSha256 = "c26d1536592274594a95882cdafe9656410e567fd25f1e85829493e8595e4677"
    $R2Mirror = "https://typhon-linux.typhon-linux-1.workers.dev/iso/typhon-1.0.0-amd64.iso"
    $Parts = @("typhon-1.0.0-amd64.iso.partaa", "typhon-1.0.0-amd64.iso.partab", "typhon-1.0.0-amd64.iso.partac")
}

$Tag = "v$Version"
$GhBase = "https://github.com/$Repo/releases/download/$Tag"
$Work = Join-Path $env:TEMP "typhon-$Version-install"
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$iso = Join-Path $Work $IsoFile

$needDownload = $true
if (Test-Path $iso) {
    $existingHash = (Get-FileHash $iso -Algorithm SHA256).Hash.ToLower()
    if ($existingHash -eq $ExpectedSha256) {
        Write-Host "Verified ISO already present at $iso — skipping download." -ForegroundColor Green
        $needDownload = $false
    }
}

if ($needDownload) {
    $singleOk = $false
    if ($R2Mirror) {
        try {
            Write-Host "Downloading $IsoFile from Cloudflare R2 CDN..." -ForegroundColor Cyan
            Invoke-WebRequest -Uri $R2Mirror -OutFile "$iso.tmp" -UseBasicParsing
            Move-Item -Force "$iso.tmp" $iso
            $singleOk = $true
        } catch {
            if (Test-Path "$iso.tmp") { Remove-Item "$iso.tmp" -Force }
            Write-Host "Cloudflare R2 mirror unavailable; falling back to GitHub Release parts..." -ForegroundColor Yellow
        }
    }
    if (-not $singleOk) {
        foreach ($p in $Parts) {
            $dstPart = Join-Path $Work $p
            if (-not (Test-Path $dstPart)) {
                Write-Host "Downloading $p..." -ForegroundColor Cyan
                Invoke-WebRequest -Uri "$GhBase/$p" -OutFile "$dstPart.tmp" -UseBasicParsing
                Move-Item -Force "$dstPart.tmp" $dstPart
            }
        }
        Write-Host "Reassembling $IsoFile..." -ForegroundColor Cyan
        if (Test-Path $iso) { Remove-Item $iso -Force }
        $outStream = [System.IO.File]::Create($iso)
        try {
            foreach ($p in $Parts) {
                $inStream = [System.IO.File]::OpenRead((Join-Path $Work $p))
                try { $inStream.CopyTo($outStream) } finally { $inStream.Close() }
            }
        } finally { $outStream.Close() }
    }
}

$got = (Get-FileHash $iso -Algorithm SHA256).Hash.ToLower()
Write-Host "expected SHA-256: $ExpectedSha256"
Write-Host "actual   SHA-256: $got"
if ($got -ne $ExpectedSha256) {
    Write-Host "CHECKSUM MISMATCH — refusing to flash!" -ForegroundColor Red
    exit 1
}
Write-Host "Checksum OK." -ForegroundColor Green

function Get-UsbDisks {
    Get-Disk | Where-Object { $_.BusType -eq "USB" -and $_.Size -ge 4GB -and -not $_.IsBoot -and -not $_.IsSystem }
}

Write-Host "Waiting for an 8 GB+ USB drive — plug it in now..." -ForegroundColor Cyan
while ($true) {
    $cands = @(Get-UsbDisks)
    if ($cands.Count -eq 1) { break }
    if ($cands.Count -gt 1) { Write-Host "Multiple USB drives plugged in — unplug all except target..." -ForegroundColor Yellow }
    Start-Sleep -Seconds 2
}
$usb = @(Get-UsbDisks)[0]

Write-Host "USB target: Disk #$($usb.Number) $($usb.FriendlyName) ($([math]::Round($usb.Size / 1GB, 1)) GB)" -ForegroundColor Green
Write-Host "ALL DATA ON THIS USB WILL BE ERASED. Press Ctrl+C within 10s to cancel." -ForegroundColor Red
for ($i = 10; $i -gt 0; $i--) {
    Write-Host "Flashing in $i s..." -ForegroundColor Yellow
    Start-Sleep -Seconds 1
}

Get-Partition -DiskNumber $usb.Number -ErrorAction SilentlyContinue | Remove-Partition -Confirm:$false -ErrorAction SilentlyContinue
Clear-Disk -Number $usb.Number -RemoveData -Confirm:$false -ErrorAction SilentlyContinue

$devPath = "\\.\PhysicalDrive$($usb.Number)"
$src = [System.IO.File]::OpenRead($iso)
try {
    $dst = New-Object System.IO.FileStream($devPath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite)
    try {
        $src.CopyTo($dst)
        $dst.Flush()
    } finally { $dst.Close() }
} finally { $src.Close() }

Write-Host "DONE! Your USB is ready to boot Typhon Linux $Version." -ForegroundColor Green
