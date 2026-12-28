<#
.SYNOPSIS
    Builds Taktlicht for Windows and packages it as a native Windows Screen Saver (Taktlicht.scr).
.DESCRIPTION
    Compiles taktlicht-desktop in release mode (with native WASAPI loopback audio and /s, /p, /c
    Windows screensaver CLI flags) and stages target\release\Taktlicht.scr.
    Right-click Taktlicht.scr -> Install (or copy to C:\Windows\System32\) to enable it in
    Windows Screen Saver Settings.
#>
param(
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root

try {
    if (-not $SkipTests) {
        Write-Host "==> Running cargo fmt, clippy, and tests..."
        cargo fmt --check
        cargo clippy --workspace --all-targets -- -D warnings
        cargo test --workspace
    }

    Write-Host "==> Building taktlicht-desktop (release)..."
    cargo build --release -p taktlicht-desktop

    $Exe = Join-Path $Root "target\release\taktlicht.exe"
    $Scr = Join-Path $Root "target\release\Taktlicht.scr"
    if (-not (Test-Path $Exe)) {
        throw "Expected binary not found: $Exe"
    }

    Copy-Item -Force $Exe $Scr
    Write-Host "==> Built standalone Windows app:    $Exe"
    Write-Host "==> Packaged Windows Screen Saver:   $Scr"
    Write-Host "    Standalone app: run taktlicht.exe directly (press F for fullscreen; uses native WASAPI loopback)."
    Write-Host "    Screen Saver:   right-click Taktlicht.scr -> Install (or copy to C:\Windows\System32\ as Administrator)."
}
finally {
    Pop-Location
}
