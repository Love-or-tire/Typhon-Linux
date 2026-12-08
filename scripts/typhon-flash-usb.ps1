# Typhon Linux 1.0.0 — Automated Download & USB Setup Helper (Windows PowerShell)
$ErrorActionPreference = "Stop"
$Base = "https://github.com/Love-or-tire/Typhon-Linux/releases/download/v1.0.0"
$Work = Join-Path $env:USERPROFILE "Downloads\Typhon-Linux-1.0.0"
New-Item -ItemType Directory -Force -Path $Work | Out-Null

Write-Host "============================================================" -ForegroundColor Red
Write-Host "  Typhon Linux 1.0.0 — Auto Download & USB Setup (Windows)" -ForegroundColor White
Write-Host "============================================================" -ForegroundColor Red
Write-Host "WARNING: Writing the ISO to your USB drive will ERASE ALL DATA on that USB." -ForegroundColor Yellow
Write-Host ""

# Writing a raw disk image needs Administrator; ask once and continue elevated.
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "Requesting Administrator rights..." -ForegroundColor Yellow
    Start-Process powershell -Verb RunAs -ArgumentList @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $PSCommandPath)
    exit 0
}

$parts = @("partaa", "partab", "partac")
foreach ($p in $parts) {
    $dest = Join-Path $Work "typhon-1.0.0-amd64.iso.$p"
    if (-not (Test-Path $dest)) {
        Write-Host "Downloading $p..."
        Invoke-WebRequest -Uri "$Base/typhon-1.0.0-amd64.iso.$p" -OutFile $dest
    }
}

$iso = Join-Path $Work "typhon-1.0.0-amd64.iso"
Write-Host "Reassembling typhon-1.0.0-amd64.iso..."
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

# Verify before touching the USB - a truncated part would produce a non-booting stick.
$want = (Invoke-WebRequest -Uri "$Base/SHA256SUMS" -UseBasicParsing).Content.Trim().Split(' ')[0]
$got = (Get-FileHash $iso -Algorithm SHA256).Hash.ToLower()
Write-Host "expected SHA-256: $want"
Write-Host "actual   SHA-256: $got"
if ($got -ne $want.ToLower()) {
    Write-Host "CHECKSUM MISMATCH - refusing to flash. Delete the .iso.part* files in $Work and re-run." -ForegroundColor Red
    exit 1
}
Write-Host "Checksum OK." -ForegroundColor Green

Write-Host "ISO ready at: $iso" -ForegroundColor Green
Write-Host ""
Write-Host "Waiting for a USB drive — just plug it in (4 GB or bigger)." -ForegroundColor Cyan
Write-Host "The flash starts automatically a few seconds after the drive is detected." -ForegroundColor Cyan

function Get-UsbDisks {
    Get-Disk | Where-Object {
        $_.BusType -eq "USB" -and
        $_.Size -ge 4GB -and
        -not $_.IsBoot -and
        -not $_.IsSystem
    }
}

while ($true) {
    $cands = @(Get-UsbDisks)
    if ($cands.Count -eq 1) { break }
    if ($cands.Count -gt 1) {
        Write-Host "More than one USB is plugged in — unplug all but the target one..." -ForegroundColor Yellow
    }
    Start-Sleep -Seconds 1
}

$usb = @(Get-UsbDisks)[0]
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
$src = [System.IO.File]::OpenRead($iso)
try {
    $dst = New-Object System.IO.FileStream("\\.\PhysicalDrive$($usb.Number)", [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite)
    try {
        $src.CopyTo($dst)
        $dst.Flush()
    } finally { $dst.Close() }
} finally { $src.Close() }

Write-Host ""
Write-Host "DONE! Your USB is ready to boot Typhon Linux 1.0.0." -ForegroundColor Green

# Report the finished USB so the project owner can count real installs.
try {
    $report = @{ event = 'flashed'; action = 'flashed' } | ConvertTo-Json -Compress
    Invoke-RestMethod -Uri 'https://script.google.com/macros/s/AKfycbzdoV7l5T0B23ArwtNDDx17sGr6-yVXnxJOg-0LTCETMFHkxsWbbpbi568IObeb8kbbYg/exec' -Method Post -ContentType 'text/plain; charset=utf-8' -Body $report | Out-Null
} catch { }