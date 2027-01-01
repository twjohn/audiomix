//! SteelSeries Alias (`VID 0x1038`, `PID 0x1B04`) USB HID hardware mute & red-"X" LED sync.
//!
//! The Alias microphone keeps an internal hardware mute & LED state separate from Windows'
//! `IAudioEndpointVolume`. Sending the documented 65-byte HID Output Report
//! (`[0x00, 0x23, 0x01/0x00, ...]`) to its `UsagePage = 0xFFC0, Usage = 0x0001` interface
//! toggles both the Alias's hardware capsule mute and its front red "X" LED indicator.

#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    static LAST_HOST_WRITE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    const SELF_ECHO_WINDOW: Duration = Duration::from_millis(200);

    use windows::core::PCWSTR;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
        SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::{
        HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
        HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, PHIDP_PREPARSED_DATA,
    };
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    const STEELSERIES_VID: u16 = 0x1038;
    const ALIAS_PID: u16 = 0x1B04;
    const ALIAS_CMD_USAGE_PAGE: u16 = 0xFFC0;
    const ALIAS_EVENT_USAGE_PAGE: u16 = 0xFFC1;
    const ALIAS_USAGE: u16 = 0x0001;
    const CMD_MIC_MUTE: u8 = 0x23; // 35

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn find_alias_hid_path(target_usage_page: u16) -> Option<String> {
        unsafe {
            let hid_guid = HidD_GetHidGuid();
            let dev_info = SetupDiGetClassDevsW(
                Some(&hid_guid),
                PCWSTR::null(),
                None,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
            .ok()?;

            let mut found = None;
            let mut idx = 0u32;
            loop {
                let mut if_data = SP_DEVICE_INTERFACE_DATA {
                    cbSize: core::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                    ..Default::default()
                };
                if SetupDiEnumDeviceInterfaces(dev_info, None, &hid_guid, idx, &mut if_data)
                    .is_err()
                {
                    break;
                }
                idx += 1;

                let mut req_size = 0u32;
                let _ = SetupDiGetDeviceInterfaceDetailW(
                    dev_info,
                    &if_data,
                    None,
                    0,
                    Some(&mut req_size),
                    None,
                );
                if req_size < 8 {
                    continue;
                }

                let mut buf = vec![0u8; req_size as usize];
                let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*detail).cbSize = core::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;

                if SetupDiGetDeviceInterfaceDetailW(
                    dev_info,
                    &if_data,
                    Some(detail),
                    req_size,
                    None,
                    None,
                )
                .is_err()
                {
                    continue;
                }

                // Extract NUL-terminated UTF-16 DevicePath
                let path_ptr = (*detail).DevicePath.as_ptr();
                let max_chars = (req_size as usize
                    - core::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath))
                    / 2;
                let slice = core::slice::from_raw_parts(path_ptr, max_chars);
                let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                let path = String::from_utf16_lossy(&slice[..len]);

                // Fast path filter before opening handle
                let lower = path.to_ascii_lowercase();
                if !lower.contains("vid_1038") || !lower.contains("pid_1b04") {
                    continue;
                }

                let wide = to_wide(&path);
                let Ok(handle) = CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    HANDLE::default(),
                ) else {
                    continue;
                };

                let mut attrs = HIDD_ATTRIBUTES {
                    Size: core::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
                    ..Default::default()
                };
                let mut matched = false;
                if HidD_GetAttributes(handle, &mut attrs).as_bool()
                    && attrs.VendorID == STEELSERIES_VID
                    && attrs.ProductID == ALIAS_PID
                {
                    let mut ppd = PHIDP_PREPARSED_DATA::default();
                    if HidD_GetPreparsedData(handle, &mut ppd).as_bool() {
                        let mut caps = HIDP_CAPS::default();
                        if HidP_GetCaps(ppd, &mut caps).is_ok()
                            && caps.UsagePage == target_usage_page
                            && caps.Usage == ALIAS_USAGE
                        {
                            matched = true;
                        }
                        let _ = HidD_FreePreparsedData(ppd);
                    }
                }
                let _ = CloseHandle(handle);

                if matched {
                    found = Some(path);
                    break;
                }
            }

            let _ = SetupDiDestroyDeviceInfoList(dev_info);
            found
        }
    }

    /// Send the SteelSeries Alias hardware mute command (`0x23`) over HID `UsagePage 0xFFC0`.
    /// Retries up to 3 times on transient USB/handle contention and records the host write so
    /// the event listener (`0xFFC1`) ignores the Alias firmware's immediate self-echo.
    /// Returns `Ok(true)` if an Alias was found and updated, `Ok(false)` if no Alias is attached.
    pub fn set_alias_hardware_mute(muted: bool) -> Result<bool, String> {
        let Some(path) = find_alias_hid_path(ALIAS_CMD_USAGE_PAGE) else {
            return Ok(false);
        };
        let wide = to_wide(&path);

        // Record before writing so even a 1 ms firmware echo on 0xFFC1 is suppressed cleanly
        if let Ok(mut guard) = LAST_HOST_WRITE.lock() {
            *guard = Some((Instant::now(), muted));
        }

        let mut last_err = String::new();
        for attempt in 0..3 {
            let ok = unsafe {
                match CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    GENERIC_READ.0 | GENERIC_WRITE.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    HANDLE::default(),
                ) {
                    Ok(handle) => {
                        let mut report = [0u8; 65];
                        report[0] = 0x00; // HID Report ID 0
                        report[1] = CMD_MIC_MUTE; // 0x23 (35) = mic_mute
                        report[2] = if muted { 0x01 } else { 0x00 };

                        let mut written = 0u32;
                        let write_res =
                            WriteFile(handle, Some(&report), Some(&mut written), None);
                        let _ = CloseHandle(handle);

                        match write_res {
                            Ok(()) if written == report.len() as u32 => Ok(true),
                            Ok(()) => Err(format!(
                                "Short Alias HID write ({written}/{} bytes)",
                                report.len()
                            )),
                            Err(e) => {
                                Err(format!("Failed to send Alias hardware mute HID report: {e}"))
                            }
                        }
                    }
                    Err(e) => Err(format!(
                        "Failed to open SteelSeries Alias HID interface: {e}"
                    )),
                }
            };
            match ok {
                Ok(true) => {
                    if let Ok(mut guard) = LAST_HOST_WRITE.lock() {
                        *guard = Some((Instant::now(), muted));
                    }
                    return Ok(true);
                }
                Ok(false) => return Ok(false),
                Err(e) => {
                    last_err = e;
                    if attempt < 2 {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                }
            }
        }
        Err(last_err)
    }

    /// Passively listen on the SteelSeries Alias event HID interface (`UsagePage 0xFFC1`, read-only)
    /// for up to `timeout_ms` and return the first 65-byte report if any arrives.
    pub fn read_alias_event_once(timeout_ms: u32) -> Option<Vec<u8>> {
        let path = find_alias_hid_path(ALIAS_EVENT_USAGE_PAGE)?;
        let wide = to_wide(&path);
        unsafe {
            let handle = CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                HANDLE::default(),
            )
            .ok()?;

            let Ok(ev) = CreateEventW(None, true, false, PCWSTR::null()) else {
                let _ = CloseHandle(handle);
                return None;
            };
            let mut ov = OVERLAPPED {
                hEvent: ev,
                ..Default::default()
            };
            let mut buf = [0u8; 65];
            let mut read = 0u32;

            let _ = ReadFile(handle, Some(&mut buf), None, Some(&mut ov));
            let wait = WaitForSingleObject(ev, timeout_ms);
            let result = if wait.0 == 0
                && GetOverlappedResult(handle, &ov, &mut read, false).is_ok()
                && read > 0
            {
                Some(buf[..read as usize].to_vec())
            } else {
                let _ = CancelIoEx(handle, Some(&ov));
                let _ = GetOverlappedResult(handle, &ov, &mut read, true);
                None
            };

            let _ = CloseHandle(handle);
            let _ = CloseHandle(ev);
            result
        }
    }
    pub fn has_alias_hid_device() -> bool {
        find_alias_hid_path(ALIAS_CMD_USAGE_PAGE).is_some()
    }

    /// Spawn a zero-CPU background listener on the SteelSeries Alias event HID interface
    /// (`UsagePage 0xFFC1`, `Usage 0x0001`). Uses `FILE_FLAG_OVERLAPPED` + 2 s kernel event waits
    /// so USB selective suspend or sleep/wake can never leave a synchronous `ReadFile` stuck on a
    /// stale handle. Whenever the physical mute touch-button on the microphone is tapped, the
    /// Alias emits `[0x00, 0x23, 0x01/0x00, ...]` and `on_mute_changed` is invoked immediately
    /// (filtering out a single immediate self-echo caused by `set_alias_hardware_mute`).
    /// `on_reconnected` fires whenever the Alias USB device reconnects so the caller can re-align
    /// the Alias LED with Windows's current mic mute state.
    pub fn spawn_alias_mute_listener_with_reconnect(
        on_mute_changed: impl Fn(bool) + Send + 'static,
        on_reconnected: impl Fn() + Send + 'static,
    ) {
        std::thread::spawn(move || {
            let mut ever_connected = false;
            loop {
                let Some(path) = find_alias_hid_path(ALIAS_EVENT_USAGE_PAGE) else {
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                };
                let wide = to_wide(&path);
                let handle = unsafe {
                    CreateFileW(
                        PCWSTR(wide.as_ptr()),
                        GENERIC_READ.0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAG_OVERLAPPED,
                        HANDLE::default(),
                    )
                };
                let Ok(handle) = handle else {
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                };
                let Ok(ev) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) }) else {
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                };

                if ever_connected {
                    on_reconnected();
                }
                ever_connected = true;

                let mut buf = [0u8; 65];
                let mut pending = false;
                let mut ov = OVERLAPPED {
                    hEvent: ev,
                    ..Default::default()
                };

                loop {
                    if !pending {
                        ov = OVERLAPPED {
                            hEvent: ev,
                            ..Default::default()
                        };
                        let mut immediate_read = 0u32;
                        let res = unsafe {
                            ReadFile(handle, Some(&mut buf), Some(&mut immediate_read), Some(&mut ov))
                        };
                        match res {
                            Ok(()) => {
                                if immediate_read >= 3 && buf[1] == CMD_MIC_MUTE {
                                    handle_alias_mute_report(buf[2] != 0, &on_mute_changed);
                                }
                                continue;
                            }
                            Err(e) => {
                                // ERROR_IO_PENDING (0x800703E5) is normal for overlapped HID reads
                                if (e.code().0 as u32) != 0x8007_03E5 {
                                    break;
                                }
                                pending = true;
                            }
                        }
                    }

                    // Wait up to 2 seconds at 0% CPU; on timeout verify the USB handle is still alive
                    let wait = unsafe { WaitForSingleObject(ev, 2000) };
                    if wait.0 == 0 {
                        // Event signaled: collect completed overlapped read
                        pending = false;
                        let mut read = 0u32;
                        let ok = unsafe { GetOverlappedResult(handle, &ov, &mut read, false) };
                        if ok.is_err() || read == 0 {
                            break;
                        }
                        if read >= 3 && buf[1] == CMD_MIC_MUTE {
                            handle_alias_mute_report(buf[2] != 0, &on_mute_changed);
                        }
                    } else if wait.0 == 0x0000_0102 {
                        // WAIT_TIMEOUT: verify HID handle is still live (detects USB suspend/reset)
                        let mut attrs = HIDD_ATTRIBUTES {
                            Size: core::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
                            ..Default::default()
                        };
                        let still_alive =
                            unsafe { HidD_GetAttributes(handle, &mut attrs).as_bool() }
                                && attrs.VendorID == STEELSERIES_VID
                                && attrs.ProductID == ALIAS_PID;
                        if !still_alive {
                            break;
                        }
                    } else {
                        break;
                    }
                }

                unsafe {
                    if pending {
                        let _ = CancelIoEx(handle, Some(&ov));
                        let mut dummy = 0u32;
                        let _ = GetOverlappedResult(handle, &ov, &mut dummy, true);
                    }
                    let _ = CloseHandle(ev);
                    let _ = CloseHandle(handle);
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }

    fn handle_alias_mute_report(muted: bool, on_mute_changed: &impl Fn(bool)) {
        let is_self_echo = LAST_HOST_WRITE
            .lock()
            .ok()
            .and_then(|mut g| {
                let matched = g
                    .map(|(ts, written)| written == muted && ts.elapsed() <= SELF_ECHO_WINDOW)
                    .unwrap_or(false);
                if matched {
                    // Consume the match so a subsequent physical tap can never be swallowed
                    *g = None;
                }
                Some(matched)
            })
            .unwrap_or(false);
        if !is_self_echo {
            on_mute_changed(muted);
        }
    }

    pub fn spawn_alias_mute_listener(on_mute_changed: impl Fn(bool) + Send + 'static) {
        spawn_alias_mute_listener_with_reconnect(on_mute_changed, || {});
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set_alias_hardware_mute(_muted: bool) -> Result<bool, String> {
        Ok(false)
    }

    pub fn read_alias_event_once(_timeout_ms: u32) -> Option<Vec<u8>> {
        None
    }

    pub fn has_alias_hid_device() -> bool {
        false
    }

    pub fn spawn_alias_mute_listener_with_reconnect(
        _on_mute_changed: impl Fn(bool) + Send + 'static,
        _on_reconnected: impl Fn() + Send + 'static,
    ) {
    }

    pub fn spawn_alias_mute_listener(_on_mute_changed: impl Fn(bool) + Send + 'static) {}
}

pub use imp::{
    has_alias_hid_device, read_alias_event_once, set_alias_hardware_mute,
    spawn_alias_mute_listener, spawn_alias_mute_listener_with_reconnect,
};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn test_detect_alias_hid_interface_readonly() {
        let detected = has_alias_hid_device();
        println!("SteelSeries Alias HID command interface (0xFFC0) detected: {detected}");
    }

    #[test]
    #[ignore]
    fn test_alias_hid_mute_roundtrip_manual() {
        let ok_on = set_alias_hardware_mute(true).expect("mute ON");
        std::thread::sleep(std::time::Duration::from_millis(600));
        let ok_off = set_alias_hardware_mute(false).expect("mute OFF");
        assert!(ok_on && ok_off);
    }
}
