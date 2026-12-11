#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
    };
    use windows::Win32::System::Threading::CreateMutexW;

    const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "AudioMix";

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

    /// Guard holding a named Windows mutex so only one AudioMix engine instance runs at a time.
    pub struct SingleInstanceGuard {
        _handle: HANDLE,
    }

    impl SingleInstanceGuard {
        pub fn acquire() -> Option<Self> {
            let name = to_wide(r"Local\AudioMixDesktopMixerSingleInstance");
            unsafe {
                let handle = CreateMutexW(None, false, PCWSTR(name.as_ptr())).ok()?;
                if GetLastError() == ERROR_ALREADY_EXISTS {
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

    pub struct SingleInstanceGuard;

    impl SingleInstanceGuard {
        pub fn acquire() -> Option<Self> {
            Some(Self)
        }
    }
}

pub use imp::{is_autostart_enabled, set_autostart_enabled, SingleInstanceGuard};
