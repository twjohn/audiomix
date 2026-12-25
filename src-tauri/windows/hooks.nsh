; AudioMix NSIS Installer & Uninstaller Hooks
; Installs all required dependencies (official EV-signed usbip-win2 driver for all 4 built-in
; virtual DSP speakers: Game, Chat, Media, Aux) and configures elevated zero-UAC startup.

!macro NSIS_HOOK_PREINSTALL
  DetailPrint "Preparing AudioMix installation (stopping any running instance)..."
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command "Get-Process -Name audiomix -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500; foreach ($u in @(\"C:\Program Files\USBip\usbip.exe\",\"C:\Program Files (x86)\USBip\usbip.exe\")) { if (Test-Path $u) { $cur=$null; $ports=@(); (& $u port 2>$null) | ForEach-Object { $t=$_.Trim(); if ($t -match \"^Port\s+(\d+):\") { $cur=$Matches[1] } elseif ($cur -and ($t -match \"1209:a01|audiomix|127\.0\.0\.1:3240/1-\")) { if ($ports -notcontains $cur) { $ports += $cur } } }; foreach ($p in $ports) { & $u detach -p $p 2>$null | Out-Null } } }"'
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Installing AudioMix Virtual Speaker driver (usbip-win2) and configuring auto-start..."
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\drivers\setup-helper.ps1" -Action PostInstall -InstallDir "$INSTDIR"'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Stopping AudioMix, detaching virtual speakers, and removing startup task..."
  IfFileExists "$INSTDIR\drivers\setup-helper.ps1" 0 +3
    nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\drivers\setup-helper.ps1" -Action PreUninstall -InstallDir "$INSTDIR"'
    Goto +2
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command "Get-Process -Name audiomix -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Unregister-ScheduledTask -TaskName AudioMixAutostart -Confirm:$false -ErrorAction SilentlyContinue"'
!macroend
