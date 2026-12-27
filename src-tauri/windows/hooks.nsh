; AudioMix NSIS Installer & Uninstaller Hooks
; Installs all required dependencies (official EV-signed usbip-win2 driver for all 4 built-in
; virtual DSP speakers: Game, Chat, Media, Aux) and configures elevated zero-UAC startup.

!macro NSIS_HOOK_PREINSTALL
  DetailPrint "Stopping any running AudioMix instance..."
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM audiomix.exe'
  Sleep 600
  IfFileExists "$INSTDIR\drivers\setup-helper.ps1" 0 +2
    nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\drivers\setup-helper.ps1" -Action PreInstall -InstallDir "$INSTDIR"'
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Installing AudioMix Virtual Speaker driver (usbip-win2) and configuring auto-start..."
  nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\drivers\setup-helper.ps1" -Action PostInstall -InstallDir "$INSTDIR"'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Stopping AudioMix, detaching virtual speakers, and removing startup task..."
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /T /IM audiomix.exe'
  Sleep 600
  IfFileExists "$INSTDIR\drivers\setup-helper.ps1" 0 +3
    nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\drivers\setup-helper.ps1" -Action PreUninstall -InstallDir "$INSTDIR"'
    Goto +2
  nsExec::ExecToLog '"$SYSDIR\schtasks.exe" /Delete /TN "AudioMixAutostart" /F'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Only delete %APPDATA%\AudioMix (presets, profiles, routing) when the user explicitly chose
  ; "Delete application data" (or /DELETEAPPDATA) and is NOT running an in-place update.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$APPDATA\AudioMix"
  ${EndIf}
!macroend
