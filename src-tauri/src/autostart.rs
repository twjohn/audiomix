#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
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
    const SHOW_EVENT_NAME: &str = r"Local\AudioMixDesktopMixerShowWindow";

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub fn is_autostart_enabled() -> bool {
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

    pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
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
            res?;
            Ok(is_autostart_enabled())
        }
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

    /// Wait on a zero-CPU Win32 named auto-reset event so relaunching AudioMix (e.g. via Desktop
    /// shortcut) immediately restores and focuses the existing tray window.
    pub fn spawn_focus_listener(on_focus: impl Fn() + Send + 'static) {
        std::thread::spawn(move || {
            let ev_name = to_wide(SHOW_EVENT_NAME);
            unsafe {
                let Ok(ev) = CreateEventW(None, false, false, PCWSTR(ev_name.as_ptr())) else {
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
                let handle = CreateMutexW(None, false, PCWSTR(name.as_ptr())).ok()?;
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

    pub fn spawn_focus_listener(_on_focus: impl Fn() + Send + 'static) {}

    pub struct SingleInstanceGuard;

    impl SingleInstanceGuard {
        pub fn acquire(_signal_focus: bool) -> Option<Self> {
            Some(Self)
        }
    }
}

pub use imp::{
    is_autostart_enabled, set_autostart_enabled, spawn_focus_listener, SingleInstanceGuard,
};
