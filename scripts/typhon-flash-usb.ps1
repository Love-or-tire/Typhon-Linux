# Typhon Linux 1.0.0 — Automated Download & USB Setup Helper (Windows PowerShell)
$ErrorActionPreference = "Stop"
$Base = "https://github.com/Love-or-tire/Typhon-linux-updates/releases/download/v1.0.0"
$Work = Join-Path $env:USERPROFILE "Downloads\Typhon-Linux-1.0.0"
New-Item -ItemType Directory -Force -Path $Work | Out-Null

Write-Host "============================================================" -ForegroundColor Red
Write-Host "  Typhon Linux 1.0.0 — Auto Download & USB Setup (Windows)" -ForegroundColor White
Write-Host "============================================================" -ForegroundColor Red
Write-Host "WARNING: Writing the ISO to your USB drive will ERASE ALL DATA on that USB." -ForegroundColor Yellow
Write-Host ""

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
$outStream = [System.IO.File]::Create($iso)
try {
    foreach ($p in $parts) {
        $inBytes = [System.IO.File]::ReadAllBytes((Join-Path $Work "typhon-1.0.0-amd64.iso.$p"))
        $outStream.Write($inBytes, 0, $inBytes.Length)
    }
} finally {
    $outStream.Close()
}

Write-Host "ISO ready at: $iso" -ForegroundColor Green
Write-Host "Opening folder — flash this ISO to your 8 GB+ USB using Rufus (DD mode) or BalenaEtcher." -ForegroundColor Cyan
Start-Process explorer.exe $Work
