<#
.SYNOPSIS
    Builds the self-contained AudioMix Windows Setup Installer (NSIS).
.DESCRIPTION
    1. Stages the official EV-signed usbip-win2 driver installer (USBip-0.9.8.1-x64.exe)
       so the setup automatically installs all dependencies for all 4 built-in virtual DSP
       channels (Game, Chat, Media, Aux) plus WebView2 Runtime.
    2. Runs the 20 automated audio-engine release unit tests.
    3. Builds the Vite frontend and Tauri v2 NSIS per-machine Windows installer.
#>
$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$driverDir = Join-Path $repoRoot "src-tauri\resources\drivers"
$driverName = "USBip-0.9.8.1-x64.exe"
$driverDest = Join-Path $driverDir $driverName
$driverUrl = "https://github.com/vadimgrn/usbip-win2/releases/download/v.0.9.8.1/$driverName"

# Ensure Node, Cargo, and WinLibs MinGW-w64 are on PATH if present
$extraPaths = @()
$fnmNode = Get-ChildItem "$env:APPDATA\fnm\node-versions" -Directory -ErrorAction SilentlyContinue |
    Sort-Object Name -Descending | Select-Object -First 1
if ($fnmNode) { $extraPaths += (Join-Path $fnmNode.FullName "installation") }
$extraPaths += "$env:USERPROFILE\.cargo\bin"
Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\BrechtSanders.WinLibs*" -Directory -ErrorAction SilentlyContinue |
    ForEach-Object { $extraPaths += (Join-Path $_.FullName "mingw64\bin") }
$env:PATH = (($extraPaths | Where-Object { Test-Path $_ }) -join ";") + ";" + $env:PATH

New-Item -ItemType Directory -Path $driverDir -Force | Out-Null

# 1. Stage official usbip-win2 driver installer
if (-not (Test-Path $driverDest)) {
    $dlCandidate = Join-Path "$env:USERPROFILE\Downloads" $driverName
    if (Test-Path $dlCandidate) {
        Write-Host "[1/4] Staging $driverName from Downloads..." -ForegroundColor Cyan
        Copy-Item $dlCandidate $driverDest -Force
    } else {
        Write-Host "[1/4] Downloading official $driverName from GitHub Releases..." -ForegroundColor Cyan
        Invoke-WebRequest -Uri $driverUrl -OutFile $driverDest -UseBasicParsing
    }
} else {
    Write-Host "[1/4] Found staged driver installer: $driverDest" -ForegroundColor Green
}

# 2. Check if audiomix.exe is running from target\release (which locks rebuild)
$running = Get-Process -Name "audiomix" -ErrorAction SilentlyContinue
if ($running) {
    Write-Warning "audiomix.exe (PID $($running.Id -join ', ')) is currently running. If linking fails with Access Denied, right-click the AudioMix tray icon -> Quit AudioMix and re-run this script."
}

Set-Location $repoRoot

# 3. Verify all Rust DSP unit tests pass
Write-Host "[2/4] Running audio-engine release unit tests..." -ForegroundColor Cyan
cargo test -p audio-engine --release
if ($LASTEXITCODE -ne 0) { throw "audio-engine unit tests failed!" }

# 4. Build self-contained NSIS Windows Setup (.exe)
Write-Host "[3/4] Building AudioMix standalone Windows Installer (NSIS)..." -ForegroundColor Cyan
npx.cmd tauri build --bundles nsis
if ($LASTEXITCODE -ne 0) { throw "Tauri NSIS build failed!" }

$installer = Get-ChildItem (Join-Path $repoRoot "target\release\bundle\nsis") -Filter "AudioMix_*_x64-setup.exe" -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1

if ($installer) {
    $topLevelDest = Join-Path $repoRoot $installer.Name
    Copy-Item $installer.FullName $topLevelDest -Force
    $sizeMb = [math]::Round($installer.Length / 1MB, 1)
    Write-Host "[4/4] Installer ready: $topLevelDest ($sizeMb MB)" -ForegroundColor Green
} else {
    Write-Warning "Build finished, but installer file was not found under target\release\bundle\nsis."
}
