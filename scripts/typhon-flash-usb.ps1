# Typhon Linux 1.0.0 — Automated Download & USB Setup Helper (Windows PowerShell)
# SPDX-License-Identifier: MIT · Copyright (c) 2026 Love-or-tire
# Recommended: save this file, then run:  powershell -ExecutionPolicy Bypass -File .\typhon-flash-usb.ps1
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = "Stop"
# Windows PowerShell 5.1 redraws the progress bar per chunk, which makes a 1.9 GB
# Invoke-WebRequest many times slower; hide it.
$ProgressPreference = "SilentlyContinue"

$Repo           = "Love-or-tire/Typhon-Linux"
$Tag            = "v1.0.0"
$Base           = "https://github.com/$Repo/releases/download/$Tag"
$ExpectedSha256 = "c26d1536592274594a95882cdafe9656410e567fd25f1e85829493e8595e4677"
$Work           = Join-Path $env:USERPROFILE "Downloads\Typhon-Linux-1.0.0"
$Persist        = Join-Path $env:LOCALAPPDATA "Typhon"

New-Item -ItemType Directory -Force -Path $Work, $Persist | Out-Null

Write-Host "============================================================" -ForegroundColor Red
Write-Host "  Typhon Linux 1.0.0 — Auto Download & USB Setup (Windows)" -ForegroundColor White
Write-Host "============================================================" -ForegroundColor Red
Write-Host "WARNING: Writing the ISO to your USB drive will ERASE ALL DATA on that USB." -ForegroundColor Yellow
Write-Host ""

# Writing a raw disk image needs Administrator; ask once, forwarding the same arguments.
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    if (-not $PSCommandPath) {
        # Run through "irm | iex" there is no file to relaunch elevated.
        Write-Host "Save this script to a file and run it from an Administrator PowerShell." -ForegroundColor Red
        exit 1
    }
    Write-Host "Requesting Administrator rights..." -ForegroundColor Yellow
    $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", ('"' + $PSCommandPath + '"'))
    if ($args.Count -gt 0) { $argList += $args }
    Start-Process powershell -Verb RunAs -ArgumentList $argList
    exit 0
}

# Optional: -IsoPath <file> skips the download when the ISO is already on disk.
$isoPath = $null
$diskNumber = $null
for ($i = 0; $i -lt $args.Count - 1; $i++) {
    if ($args[$i] -eq "-IsoPath")    { $isoPath = $args[$i + 1] }
    if ($args[$i] -eq "-DiskNumber") { $diskNumber = [int]$args[$i + 1] }
}

$parts = @("partaa", "partab", "partac")
$iso = $isoPath
if (-not $iso) {
    foreach ($p in $parts) {
        $dest = Join-Path $Work "typhon-1.0.0-amd64.iso.$p"
        if (-not (Test-Path $dest)) {
            Write-Host "Downloading typhon-1.0.0-amd64.iso.$p ..." -ForegroundColor Cyan
            # Retry loop: one dropped connection must not leave a truncated part behind.
            for ($attempt = 1; ; $attempt++) {
                try {
                    # Download to .tmp first: a part only gets its final name once complete,
                    # so a re-run never skips a truncated file.
                    Invoke-WebRequest -Uri "$Base/typhon-1.0.0-amd64.iso.$p" -OutFile "$dest.tmp" -UseBasicParsing
                    Move-Item -Force "$dest.tmp" $dest
                    break
                } catch {
                    if ($attempt -ge 5) { throw }
                    Write-Host "  retry $attempt/5 after: $($_.Exception.Message)" -ForegroundColor Yellow
                    Start-Sleep -Seconds 3
                }
            }
        }
    }

    $iso = Join-Path $Work "typhon-1.0.0-amd64.iso"
    Write-Host "Reassembling typhon-1.0.0-amd64.iso..." -ForegroundColor Cyan
    if (Test-Path $iso) { Remove-Item $iso -Force }
    $outStream = [System.IO.File]::Create($iso)
    try {
        foreach ($p in $parts) {
            $inStream = [System.IO.File]::OpenRead((Join-Path $Work "typhon-1.0.0-amd64.iso.$p"))
            try { $inStream.CopyTo($outStream) } finally { $inStream.Close() }
        }
    } finally {
        $outStream.Close()
    }
}

# Verify before touching the USB - a truncated part would produce a non-booting stick.
$got = (Get-FileHash $iso -Algorithm SHA256).Hash.ToLower()
Write-Host "expected SHA-256: $ExpectedSha256"
Write-Host "actual   SHA-256: $got"
if ($got -ne $ExpectedSha256) {
    Write-Host "CHECKSUM MISMATCH - refusing to flash. Delete the .iso.part* files in $Work and re-run." -ForegroundColor Red
    exit 1
}
Write-Host "Checksum OK." -ForegroundColor Green
Write-Host "ISO ready at: $iso" -ForegroundColor Green
Write-Host ""

function Get-UsbDisks {
    Get-Disk | Where-Object {
        $_.BusType -eq "USB" -and
        $_.Size -ge 4GB -and
        -not $_.IsBoot -and
        -not $_.IsSystem
    }
}

if ($null -ne $diskNumber) {
    $usb = Get-Disk -Number $diskNumber
    if ($usb.BusType -ne "USB") { throw "Disk $diskNumber is not a USB drive (BusType=$($usb.BusType))." }
    if ($usb.IsBoot -or $usb.IsSystem) { throw "Disk $diskNumber hosts the running system. Refusing." }
} else {
    Write-Host "Waiting for a USB drive — just plug it in (8 GB or bigger)." -ForegroundColor Cyan
    Write-Host "The flash starts automatically a few seconds after the drive is detected." -ForegroundColor Cyan
    while ($true) {
        $cands = @(Get-UsbDisks)
        if ($cands.Count -eq 1) { break }
        if ($cands.Count -gt 1) {
            Write-Host "More than one USB is plugged in — unplug all but the target one..." -ForegroundColor Yellow
        }
        Start-Sleep -Seconds 1
    }
    $usb = @(Get-UsbDisks)[0]
}

Write-Host ""
Write-Host "USB detected: disk #$($usb.Number)  $($usb.FriendlyName)  $([math]::Round($usb.Size / 1GB, 1)) GB" -ForegroundColor Green
Write-Host "ALL DATA ON THIS USB WILL BE ERASED. Press Ctrl+C to cancel." -ForegroundColor Red
for ($i = 10; $i -gt 0; $i--) {
    Write-Host "Starting in $i s ..." -ForegroundColor Yellow
    Start-Sleep -Seconds 1
}

Write-Host "Preparing disk..." -ForegroundColor Cyan
Get-Partition -DiskNumber $usb.Number -ErrorAction SilentlyContinue | Remove-Partition -Confirm:$false -ErrorAction SilentlyContinue
Clear-Disk -Number $usb.Number -RemoveData -Confirm:$false -ErrorAction SilentlyContinue

Write-Host "Writing Typhon Linux 1.0.0 to $($usb.FriendlyName)..." -ForegroundColor Cyan
$devPath = [string]::Concat("\\.\PhysicalDrive", $usb.Number)
$src = [System.IO.File]::OpenRead($iso)
try {
    $dst = New-Object System.IO.FileStream($devPath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite)
    try {
        $src.CopyTo($dst)
        $dst.Flush()
    } finally { $dst.Close() }
} finally { $src.Close() }

Write-Host ""
Write-Host "DONE! Your USB is ready to boot Typhon Linux 1.0.0." -ForegroundColor Green

# --- Opt-in boot marker (default OFF). Set $env:TYPHON_BOOT_REPORT = "1" to enable.
# Nothing leaves the machine here: a random id + model string is written to the stick,
# and the running system reports it once, then deletes the marker.
if ($env:TYPHON_BOOT_REPORT -eq "1") {
    try {
        $boot = Join-Path $Persist "boot.json"
        if (-not (Test-Path $boot)) {
            $id = ([guid]::NewGuid().ToString("N")).Substring(0, 16)
            $model = [string]$usb.FriendlyName
            $created = (Get-Date).ToUniversalTime().ToString("s") + "Z"
            ("{""machineId"":""$id"",""model"":""$model"",""createdAt"":""$created""}") | Set-Content -Path $boot -Encoding UTF8
        }
        $vol = Get-Volume | Where-Object { $_.DriveType -eq "Removable" -and $_.DriveLetter } | Select-Object -First 1
        if ($vol) {
            $target = [string]::Concat($vol.DriveLetter, ":\typhon-boot.json")
            Copy-Item -Path $boot -Destination $target -Force
            Write-Host "Boot-report marker written to $target (opt-in)." -ForegroundColor DarkGray
        }
    } catch {
        Write-Host "Boot-report marker skipped: $($_.Exception.Message)" -ForegroundColor DarkGray
    }
}
