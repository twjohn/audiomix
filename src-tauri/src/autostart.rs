#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL, LocalFree,
    };
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject,
        EVENT_MODIFY_STATE, INFINITE,
    };

    const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "AudioMix";
    const BOOT_TASK_NAME: &str = "AudioMixAutostart";
    const SHOW_EVENT_NAME: &str = r"Local\AudioMixDesktopMixerShowWindow";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum BootTaskState {
        Missing,
        Enabled,
        Disabled,
    }

    fn query_scheduled_boot_task() -> BootTaskState {
        let Ok(out) = Command::new("schtasks.exe")
            .args(["/Query", "/TN", BOOT_TASK_NAME, "/FO", "CSV", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return BootTaskState::Missing;
        };
        if !out.status.success() {
            return BootTaskState::Missing;
        }
        let stdout = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        if stdout.contains("\"disabled\"") {
            BootTaskState::Disabled
        } else {
            BootTaskState::Enabled
        }
    }

    fn has_run_registry_entry() -> bool {
        let subkey = to_wide(RUN_SUBKEY);
        let value_name = to_wide(VALUE_NAME);
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_err()
            {
                return false;
            }
            let mut size: u32 = 0;
            let exists = RegQueryValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                None,
                None,
                None,
                Some(&mut size),
            )
            .is_ok()
                && size > 0;
            let _ = RegCloseKey(hkey);
            exists
        }
    }

    fn set_run_registry_entry(enabled: bool) -> Result<(), String> {
        let subkey = to_wide(RUN_SUBKEY);
        let value_name = to_wide(VALUE_NAME);
        unsafe {
            let mut hkey = HKEY::default();
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_WRITE,
                &mut hkey,
            )
            .ok()
            .map_err(|e| format!("Failed to open Windows Run registry key: {e}"))?;

            let res = if enabled {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("Failed to resolve executable path: {e}"))?;
                let cmd = format!("\"{}\" --minimized", exe.display());
                let wide_cmd = to_wide(&cmd);
                let byte_slice = core::slice::from_raw_parts(
                    wide_cmd.as_ptr() as *const u8,
                    wide_cmd.len() * 2,
                );
                RegSetValueExW(
                    hkey,
                    PCWSTR(value_name.as_ptr()),
                    0,
                    REG_SZ,
                    Some(byte_slice),
                )
                .ok()
                .map_err(|e| format!("Failed to register startup entry: {e}"))
            } else {
                let _ = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
                Ok(())
            };

            let _ = RegCloseKey(hkey);
            res
        }
    }

    pub fn is_autostart_enabled() -> bool {
        query_scheduled_boot_task() == BootTaskState::Enabled || has_run_registry_entry()
    }

    pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
        let task_state = query_scheduled_boot_task();
        if task_state != BootTaskState::Missing {
            // Keep HKCU\...\Run clean so AudioMix never double-launches alongside Task Scheduler
            let _ = set_run_registry_entry(false);
            let flag = if enabled { "/ENABLE" } else { "/DISABLE" };
            let out = Command::new("schtasks.exe")
                .args(["/Change", "/TN", BOOT_TASK_NAME, flag])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Failed to invoke schtasks.exe: {e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    format!("Failed to update Windows Scheduled Task '{BOOT_TASK_NAME}' (run AudioMix as Administrator).")
                } else {
                    format!("Failed to update '{BOOT_TASK_NAME}': {err}")
                });
            }
            return Ok(is_autostart_enabled());
        }

        set_run_registry_entry(enabled)?;
        Ok(is_autostart_enabled())
    }

    /// Registers (or updates) the elevated `AudioMixAutostart` Windows Scheduled Task so AudioMix
    /// starts minimized with admin rights on login (zero UAC prompts, auto-attaches Virtual Speakers).
    /// If AudioMix is not currently elevated, triggers a standard Windows UAC prompt cleanly.
    pub fn install_elevated_boot_task() -> Result<bool, String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Failed to resolve executable path: {e}"))?;
        let exe_escaped = exe.display().to_string().replace('\'', "''");
        let ps_body = format!(
            "$ErrorActionPreference = 'Stop'\r\n\
             $exe = '{exe_escaped}'\r\n\
             $act = New-ScheduledTaskAction -Execute $exe -Argument '--minimized'\r\n\
             $trg = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME\r\n\
             $set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)\r\n\
             Register-ScheduledTask -TaskName '{BOOT_TASK_NAME}' -Action $act -Trigger $trg -Settings $set -RunLevel Highest -Force | Out-Null\r\n"
        );

        let script_path = std::env::temp_dir().join(format!(
            "audiomix-boot-task-{}.ps1",
            std::process::id()
        ));
        std::fs::write(&script_path, ps_body)
            .map_err(|e| format!("Failed to prepare boot task script: {e}"))?;

        let run_res = if audio_engine::usbip_audio::is_process_elevated() {
            Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    &script_path.to_string_lossy(),
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Failed to launch PowerShell: {e}"))
        } else {
            let escaped_script = script_path.to_string_lossy().replace('\'', "''");
            let elevate_cmd = format!(
                "$p = Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -PassThru -Wait \
                 -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-File','{escaped_script}'); \
                 exit $p.ExitCode"
            );
            Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &elevate_cmd])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Failed to prompt for administrator permission: {e}"))
        };

        let _ = std::fs::remove_file(&script_path);
        let status = run_res?;
        if !status.success() {
            return Err(
                "Could not register the elevated Boot Task (UAC prompt was canceled or blocked)."
                    .to_string(),
            );
        }

        // Remove legacy HKCU\...\Run entry so AudioMix never double-launches alongside Task Scheduler
        let _ = set_run_registry_entry(false);
        Ok(is_autostart_enabled())
    }

    /// Signal an already-running background/tray instance of AudioMix to show and focus its window.
    fn signal_existing_instance() {
        let ev_name = to_wide(SHOW_EVENT_NAME);
        unsafe {
            if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(ev_name.as_ptr())) {
                let _ = SetEvent(ev);
                let _ = CloseHandle(ev);
            }
        }
    }

    /// Invoke `f` with a permissive `SECURITY_ATTRIBUTES` allowing Authenticated Users full access
    /// and Low-Integrity write (`D:(A;;GA;;;AU)S:(ML;;NW;;;LW)`), so non-elevated shortcuts or the
    /// installer Finish page can detect and wake an elevated `AudioMixAutostart` tray instance.
    unsafe fn with_permissive_sa<T>(f: impl FnOnce(Option<*const SECURITY_ATTRIBUTES>) -> T) -> T {
        let sddl = to_wide("D:(A;;GA;;;AU)S:(ML;;NW;;;LW)");
        let mut sd = PSECURITY_DESCRIPTOR::default();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .is_ok()
        {
            let sa = SECURITY_ATTRIBUTES {
                nLength: core::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd.0,
                bInheritHandle: false.into(),
            };
            let res = f(Some(&sa as *const SECURITY_ATTRIBUTES));
            let _ = LocalFree(HLOCAL(sd.0));
            res
        } else {
            f(None)
        }
    }

    /// Wait on a zero-CPU Win32 named auto-reset event so relaunching AudioMix (e.g. via Desktop
    /// shortcut or installer Finish page) immediately restores and focuses the existing tray window,
    /// even when the background instance is running elevated (Admin) and the shortcut is non-elevated.
    pub fn spawn_focus_listener(on_focus: impl Fn() + Send + 'static) {
        std::thread::spawn(move || {
            let ev_name = to_wide(SHOW_EVENT_NAME);
            unsafe {
                let Ok(ev) = with_permissive_sa(|sa| {
                    CreateEventW(sa, false, false, PCWSTR(ev_name.as_ptr()))
                }) else {
                    return;
                };
                loop {
                    let wait = WaitForSingleObject(ev, INFINITE);
                    if wait.0 == 0 {
                        on_focus();
                    } else {
                        break;
                    }
                }
                let _ = CloseHandle(ev);
            }
        });
    }

    /// Guard holding a named Windows mutex so only one AudioMix engine instance runs at a time.
    /// If another instance is already running, signals it to restore/focus its window before exiting.
    pub struct SingleInstanceGuard {
        _handle: HANDLE,
    }

    impl SingleInstanceGuard {
        pub fn acquire(signal_focus: bool) -> Option<Self> {
            let name = to_wide(r"Local\AudioMixDesktopMixerSingleInstance");
            unsafe {
                let handle = match with_permissive_sa(|sa| {
                    CreateMutexW(sa, false, PCWSTR(name.as_ptr()))
                }) {
                    Ok(h) => h,
                    Err(_) => {
                        // Even if an older elevated instance holds a tighter mutex ACL, still wake it
                        if signal_focus {
                            signal_existing_instance();
                        }
                        return None;
                    }
                };
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    if signal_focus {
                        signal_existing_instance();
                    }
                    let _ = CloseHandle(handle);
                    return None;
                }
                Some(Self { _handle: handle })
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_autostart_enabled() -> bool {
        false
    }

    pub fn set_autostart_enabled(_enabled: bool) -> Result<bool, String> {
        Ok(false)
    }

    pub fn install_elevated_boot_task() -> Result<bool, String> {
        Err("Elevated boot task is only available on Windows.".to_string())
    }

    pub fn spawn_focus_listener(_on_focus: impl Fn() + Send + 'static) {}

    pub struct SingleInstanceGuard;

    impl SingleInstanceGuard {
        pub fn acquire(_signal_focus: bool) -> Option<Self> {
            Some(Self)
        }
    }
}

pub use imp::{
    install_elevated_boot_task, is_autostart_enabled, set_autostart_enabled, spawn_focus_listener,
    SingleInstanceGuard,
};
