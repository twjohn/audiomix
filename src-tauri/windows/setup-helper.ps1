param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("PreInstall", "PostInstall", "PreUninstall")]
    [string]$Action,

    [Parameter(Mandatory = $true)]
    [string]$InstallDir
)

$ErrorActionPreference = "Continue"

function Find-UsbipExe {
    foreach ($p in @(
        "C:\Program Files\USBip\usbip.exe",
        "C:\Program Files (x86)\USBip\usbip.exe"
    )) {
        if (Test-Path $p) { return $p }
    }
    return $null
}

function Detach-AudioMixPorts {
    $usbip = Find-UsbipExe
    if (-not $usbip) { return }
    $lines = & $usbip port 2>$null
    if (-not $lines) { return }
    $curPort = $null
    $ports = @()
    foreach ($line in $lines) {
        $t = "$line".Trim()
        if ($t -match '^Port\s+(\d+):') {
            $curPort = $Matches[1]
        } elseif ($curPort -and ($t -match '1209:a01|audiomix|127\.0\.0\.1:3240/1-')) {
            if ($ports -notcontains $curPort) {
                $ports += $curPort
            }
        }
    }
    foreach ($p in $ports) {
        & $usbip detach -p $p 2>$null | Out-Null
    }
}

function Get-InteractiveUser {
    try {
        $cs = Get-CimInstance Win32_ComputerSystem -ErrorAction SilentlyContinue
        if ($cs -and $cs.UserName) {
            return $cs.UserName
        }
    } catch {}
    if ($env:USERDOMAIN -and $env:USERNAME) {
        return "$($env:USERDOMAIN)\$($env:USERNAME)"
    }
    return $env:USERNAME
}

if ($Action -eq "PreInstall") {
    Write-Output "Stopping running AudioMix process and detaching virtual speakers..."
    Get-Process -Name "audiomix" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300
    Detach-AudioMixPorts
    exit 0
}

if ($Action -eq "PostInstall") {
    # 1. Install bundled EV-signed usbip-win2 kernel bus driver if not already installed
    #    (powers AudioMix's 4 built-in playback-only virtual speakers: Game, Chat, Media, Aux)
    $usbip = Find-UsbipExe
    if (-not $usbip) {
        $driverInstaller = Get-ChildItem (Join-Path $InstallDir "drivers") -Filter "USBip-*.exe" -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if ($driverInstaller) {
            Write-Output "Installing usbip-win2 virtual USB bus driver ($($driverInstaller.Name))..."
            $proc = Start-Process -FilePath $driverInstaller.FullName `
                -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/NOICONS" `
                -Wait -PassThru -WindowStyle Hidden
            Write-Output "usbip-win2 installer exited with code $($proc.ExitCode)."
            # Clean up any stray Start Menu / Desktop shortcuts created by the bundled driver installer
            Remove-Item -Path "C:\ProgramData\Microsoft\Windows\Start Menu\Programs\USBip" -Recurse -Force -ErrorAction SilentlyContinue
            Get-ChildItem -Path "$env:PUBLIC\Desktop" -Filter "*USBip*.lnk" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
        } else {
            Write-Output "Bundled usbip-win2 installer not found in $InstallDir\drivers."
        }
    } else {
        Write-Output "usbip-win2 already installed at $usbip."
    }

    # 2. Clean up any legacy HKCU\...\Run\AudioMix entry to prevent double-launching on boot
    Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "AudioMix" -ErrorAction SilentlyContinue

    # 3. Register elevated Windows Scheduled Task so all 4 virtual channels attach silently on login (zero UAC)
    $exePath = Join-Path $InstallDir "audiomix.exe"
    if (Test-Path $exePath) {
        $targetUser = Get-InteractiveUser
        Write-Output "Registering elevated startup task AudioMixAutostart for $targetUser..."
        try {
            $act = New-ScheduledTaskAction -Execute $exePath -Argument "--minimized"
            $trg = New-ScheduledTaskTrigger -AtLogOn -User $targetUser
            $set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
            $prn = New-ScheduledTaskPrincipal -UserId $targetUser -LogonType Interactive -RunLevel Highest
            Register-ScheduledTask -TaskName "AudioMixAutostart" -Action $act -Trigger $trg -Settings $set -Principal $prn -Force | Out-Null

            # 4. Launch elevated AudioMix immediately in background so all 4 virtual speakers attach
            #    before the installer Finish page opens the console window!
            Start-ScheduledTask -TaskName "AudioMixAutostart" -ErrorAction SilentlyContinue
            Start-Sleep -Milliseconds 1200
        } catch {
            Write-Output "Warning: could not register scheduled task: $_"
        }
    }
    exit 0
}

if ($Action -eq "PreUninstall") {
    Write-Output "Stopping running AudioMix process..."
    Get-Process -Name "audiomix" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500

    Write-Output "Detaching AudioMix virtual speakers..."
    Detach-AudioMixPorts

    Write-Output "Removing AudioMixAutostart scheduled task and startup entries..."
    Unregister-ScheduledTask -TaskName "AudioMixAutostart" -Confirm:$false -ErrorAction SilentlyContinue
    Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "AudioMix" -ErrorAction SilentlyContinue
    exit 0
}
