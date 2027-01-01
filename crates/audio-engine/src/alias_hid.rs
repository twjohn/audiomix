//! SteelSeries Alias (`VID 0x1038`, `PID 0x1B04`) USB HID hardware mute & red-"X" LED sync.
//!
//! The Alias microphone keeps an internal hardware mute & LED state separate from Windows'
//! `IAudioEndpointVolume`:
//! - **Write mute (`0xFFC0`, cmd `0x23`):** 65-byte Output Report `[0x00, 0x23, 0x01/0x00, ...]`
//!   toggles both the Alias's hardware capsule mute and its front red "X" LED indicator.
//! - **Read live mute (`0xFFC0`, cmd `0x20`):** 65-byte status query `[0x00, 0x20, ...]` replies
//!   with `[0x00, 0x20, <muted: 0|1>, ...]` even after a cold boot without SteelSeries GG running
//!   (when the firmware suppresses unsolicited `0xFFC1` interrupt reports).
//! - **Event interrupts (`0xFFC1`):** Listened via overlapped I/O alongside a 150 ms `0x20` check
//!   so physical mute button taps are detected in <1 ms when `0xFFC1` is active and <=150 ms
//!   otherwise, with zero SteelSeries GG dependency.

#[cfg(windows)]
mod imp {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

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
    use windows::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};

    const STEELSERIES_VID: u16 = 0x1038;
    const ALIAS_PID: u16 = 0x1B04;
    const ALIAS_CMD_USAGE_PAGE: u16 = 0xFFC0;
    const ALIAS_EVENT_USAGE_PAGE: u16 = 0xFFC1;
    const ALIAS_USAGE: u16 = 0x0001;
    const CMD_GET_STATUS: u8 = 0x20;
    const CMD_MIC_MUTE: u8 = 0x23; // 35

    /// Serializes all `0xFFC0` command writes (`0x23`) and status queries (`0x20`) so
    /// replies on `0xFFC0` can never interleave between host writes and the background poller.
    static HID_CMD_LOCK: Mutex<()> = Mutex::new(());
    /// Tracks the last host write timestamp & state to suppress immediate firmware self-echoes.
    static LAST_HOST_WRITE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    /// Last Alias hardware mute state known to AudioMix (`0` = unknown, `1` = live, `2` = muted).
    static LAST_KNOWN_ALIAS_MUTED: AtomicU8 = AtomicU8::new(0);
    const SELF_ECHO_WINDOW: Duration = Duration::from_millis(250);

    #[inline]
    fn encode_mute_state(muted: bool) -> u8 {
        if muted {
            2
        } else {
            1
        }
    }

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

    /// Query the SteelSeries Alias's live hardware mute state (`0x20`) over an open overlapped
    /// `0xFFC0` handle. Returns `Some(true)` when muted (red "X" ON), `Some(false)` when live,
    /// or `None` on I/O error / timeout.
    unsafe fn query_alias_status_on_handle(handle: HANDLE, ev_r: HANDLE, ev_w: HANDLE) -> Option<bool> {
        let mut req = [0u8; 65];
        req[0] = 0x00;
        req[1] = CMD_GET_STATUS;
        let mut resp = [0u8; 65];

        // Queue async read before writing so the firmware reply is never missed
        let _ = ResetEvent(ev_r);
        let mut ov_r = OVERLAPPED {
            hEvent: ev_r,
            ..Default::default()
        };
        let r_res = ReadFile(handle, Some(&mut resp), None, Some(&mut ov_r));
        let r_pending = match r_res {
            Ok(()) => false,
            Err(e) if (e.code().0 as u32) == 0x8007_03E5 => true,
            Err(_) => return None,
        };

        let _ = ResetEvent(ev_w);
        let mut ov_w = OVERLAPPED {
            hEvent: ev_w,
            ..Default::default()
        };
        let w_res = WriteFile(handle, Some(&req), None, Some(&mut ov_w));
        let w_ok = match w_res {
            Ok(()) => true,
            Err(e) if (e.code().0 as u32) == 0x8007_03E5 => {
                if WaitForSingleObject(ev_w, 250).0 == 0 {
                    let mut written = 0u32;
                    GetOverlappedResult(handle, &ov_w, &mut written, false).is_ok()
                        && written == req.len() as u32
                } else {
                    let _ = CancelIoEx(handle, Some(&ov_w));
                    let mut dummy = 0u32;
                    let _ = GetOverlappedResult(handle, &ov_w, &mut dummy, true);
                    false
                }
            }
            Err(_) => false,
        };

        if !w_ok {
            if r_pending {
                let _ = CancelIoEx(handle, Some(&ov_r));
                let mut dummy = 0u32;
                let _ = GetOverlappedResult(handle, &ov_r, &mut dummy, true);
            }
            return None;
        }

        let got_reply = if !r_pending {
            true
        } else if WaitForSingleObject(ev_r, 250).0 == 0 {
            let mut read = 0u32;
            GetOverlappedResult(handle, &ov_r, &mut read, false).is_ok() && read >= 3
        } else {
            let _ = CancelIoEx(handle, Some(&ov_r));
            let mut dummy = 0u32;
            let _ = GetOverlappedResult(handle, &ov_r, &mut dummy, true);
            false
        };

        if got_reply && resp[1] == CMD_GET_STATUS {
            Some(resp[2] != 0)
        } else {
            None
        }
    }

    /// Query the SteelSeries Alias's current live hardware mute state (`CMD 0x20` on `0xFFC0`).
    /// Works standalone even when SteelSeries GG is not running.
    pub fn get_alias_hardware_mute() -> Option<bool> {
        let _cmd_guard = HID_CMD_LOCK.lock().ok()?;
        let path = find_alias_hid_path(ALIAS_CMD_USAGE_PAGE)?;
        let wide = to_wide(&path);
        unsafe {
            let handle = CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                HANDLE::default(),
            )
            .ok()?;
            let Ok(ev_r) = CreateEventW(None, true, false, PCWSTR::null()) else {
                let _ = CloseHandle(handle);
                return None;
            };
            let Ok(ev_w) = CreateEventW(None, true, false, PCWSTR::null()) else {
                let _ = CloseHandle(ev_r);
                let _ = CloseHandle(handle);
                return None;
            };
            let res = query_alias_status_on_handle(handle, ev_r, ev_w);
            let _ = CloseHandle(ev_w);
            let _ = CloseHandle(ev_r);
            let _ = CloseHandle(handle);
            res
        }
    }

    /// Send the SteelSeries Alias hardware mute command (`0x23`) over HID `UsagePage 0xFFC0`.
    /// Retries up to 3 times on transient USB/handle contention and records the host write so
    /// both `0xFFC1` interrupts and `0x20` status polls ignore the host-initiated change.
    /// Returns `Ok(true)` if an Alias was found and updated, `Ok(false)` if no Alias is attached.
    pub fn set_alias_hardware_mute(muted: bool) -> Result<bool, String> {
        let _cmd_guard = HID_CMD_LOCK
            .lock()
            .map_err(|_| "Alias HID command lock poisoned".to_string())?;
        let Some(path) = find_alias_hid_path(ALIAS_CMD_USAGE_PAGE) else {
            return Ok(false);
        };
        let wide = to_wide(&path);

        // Record before writing so even a 1 ms firmware echo on 0xFFC1 is suppressed cleanly
        LAST_KNOWN_ALIAS_MUTED.store(encode_mute_state(muted), Ordering::Release);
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
                    LAST_KNOWN_ALIAS_MUTED.store(encode_mute_state(muted), Ordering::Release);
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

    fn dispatch_physical_mute_change(muted: bool, from_interrupt: bool, on_mute_changed: &impl Fn(bool)) {
        let code = encode_mute_state(muted);
        let prev = LAST_KNOWN_ALIAS_MUTED.load(Ordering::Acquire);

        if from_interrupt {
            let is_self_echo = LAST_HOST_WRITE
                .lock()
                .ok()
                .and_then(|mut g| {
                    let matched = g
                        .map(|(ts, written)| written == muted && ts.elapsed() <= SELF_ECHO_WINDOW)
                        .unwrap_or(false);
                    if matched {
                        *g = None;
                    }
                    Some(matched)
                })
                .unwrap_or(false);
            if is_self_echo {
                LAST_KNOWN_ALIAS_MUTED.store(code, Ordering::Release);
                return;
            }
        } else {
            // Poll result: if it already matches what AudioMix knows, nothing changed
            if prev == code {
                return;
            }
            // Ignore any brief stale read right after a host write while firmware settles
            let recent_opposite_write = LAST_HOST_WRITE
                .lock()
                .ok()
                .and_then(|g| *g)
                .map(|(ts, written)| written != muted && ts.elapsed() <= Duration::from_millis(120))
                .unwrap_or(false);
            if recent_opposite_write {
                return;
            }
        }

        LAST_KNOWN_ALIAS_MUTED.store(code, Ordering::Release);
        on_mute_changed(muted);
    }

    /// Spawn a background listener for the SteelSeries Alias physical mute button that combines:
    /// 1. Overlapped HID event reads on `UsagePage 0xFFC1` (<1 ms latency when GG has enabled interrupts), and
    /// 2. A lightweight 150 ms `CMD 0x20` live status poll on `UsagePage 0xFFC0` so physical button taps
    ///    ALWAYS update AudioMix even after a cold boot without SteelSeries GG running.
    /// Automatically detects USB disconnects / sleep-wake resets and invokes `on_reconnected`.
    pub fn spawn_alias_mute_listener_with_reconnect(
        on_mute_changed: impl Fn(bool) + Send + 'static,
        on_reconnected: impl Fn() + Send + 'static,
    ) {
        std::thread::spawn(move || {
            let mut ever_connected = false;
            loop {
                let Some(cmd_path) = find_alias_hid_path(ALIAS_CMD_USAGE_PAGE) else {
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                };
                let cmd_wide = to_wide(&cmd_path);
                let cmd_handle = unsafe {
                    CreateFileW(
                        PCWSTR(cmd_wide.as_ptr()),
                        GENERIC_READ.0 | GENERIC_WRITE.0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAG_OVERLAPPED,
                        HANDLE::default(),
                    )
                };
                let Ok(cmd_handle) = cmd_handle else {
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                };
                let Ok(ev_cmd_r) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) })
                else {
                    unsafe {
                        let _ = CloseHandle(cmd_handle);
                    }
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                };
                let Ok(ev_cmd_w) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) })
                else {
                    unsafe {
                        let _ = CloseHandle(ev_cmd_r);
                        let _ = CloseHandle(cmd_handle);
                    }
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                };

                // Also open optional 0xFFC1 interrupt interface for <1 ms events when active
                let evt_pair: Option<(HANDLE, HANDLE)> = find_alias_hid_path(ALIAS_EVENT_USAGE_PAGE)
                    .and_then(|evt_path| unsafe {
                        let wide = to_wide(&evt_path);
                        let h = CreateFileW(
                            PCWSTR(wide.as_ptr()),
                            GENERIC_READ.0,
                            FILE_SHARE_READ | FILE_SHARE_WRITE,
                            None,
                            OPEN_EXISTING,
                            FILE_FLAG_OVERLAPPED,
                            HANDLE::default(),
                        )
                        .ok()?;
                        let ev = CreateEventW(None, true, false, PCWSTR::null()).ok();
                        match ev {
                            Some(e) => Some((h, e)),
                            None => {
                                let _ = CloseHandle(h);
                                None
                            }
                        }
                    });

                if ever_connected {
                    on_reconnected();
                } else {
                    // Seed initial known state from live hardware if not yet set by startup sync
                    if LAST_KNOWN_ALIAS_MUTED.load(Ordering::Acquire) == 0 {
                        if let Ok(_g) = HID_CMD_LOCK.lock() {
                            if let Some(m) =
                                unsafe { query_alias_status_on_handle(cmd_handle, ev_cmd_r, ev_cmd_w) }
                            {
                                LAST_KNOWN_ALIAS_MUTED
                                    .store(encode_mute_state(m), Ordering::Release);
                            }
                        }
                    }
                }
                ever_connected = true;

                let mut evt_buf = [0u8; 65];
                let mut evt_pending = false;
                let mut evt_ov = OVERLAPPED::default();
                let mut consecutive_poll_fails: u8 = 0;

                loop {
                    if let Some((evt_h, evt_ev)) = evt_pair {
                        if !evt_pending {
                            unsafe {
                                let _ = ResetEvent(evt_ev);
                            }
                            evt_ov = OVERLAPPED {
                                hEvent: evt_ev,
                                ..Default::default()
                            };
                            let res = unsafe {
                                ReadFile(evt_h, Some(&mut evt_buf), None, Some(&mut evt_ov))
                            };
                            match res {
                                Ok(()) => {
                                    let mut got = 0u32;
                                    if unsafe {
                                        GetOverlappedResult(evt_h, &evt_ov, &mut got, false)
                                    }
                                    .is_ok()
                                        && got >= 3
                                        && evt_buf[1] == CMD_MIC_MUTE
                                    {
                                        dispatch_physical_mute_change(
                                            evt_buf[2] != 0,
                                            true,
                                            &on_mute_changed,
                                        );
                                    }
                                    continue;
                                }
                                Err(e) if (e.code().0 as u32) == 0x8007_03E5 => {
                                    evt_pending = true;
                                }
                                Err(_) => break,
                            }
                        }

                        // Wait 150 ms at 0% CPU for instant 0xFFC1 interrupt; on timeout poll 0x20
                        let wait = unsafe { WaitForSingleObject(evt_ev, 150) };
                        if wait.0 == 0 {
                            evt_pending = false;
                            let mut read = 0u32;
                            if unsafe { GetOverlappedResult(evt_h, &evt_ov, &mut read, false) }
                                .is_err()
                                || read == 0
                            {
                                break;
                            }
                            if read >= 3 && evt_buf[1] == CMD_MIC_MUTE {
                                dispatch_physical_mute_change(
                                    evt_buf[2] != 0,
                                    true,
                                    &on_mute_changed,
                                );
                            }
                            continue;
                        } else if wait.0 != 0x0000_0102 {
                            break;
                        }
                    } else {
                        std::thread::sleep(Duration::from_millis(150));
                    }

                    // 150 ms standalone hardware status poll (`CMD 0x20` on `0xFFC0`)
                    let polled = {
                        if let Ok(_cmd_guard) = HID_CMD_LOCK.try_lock() {
                            Some(unsafe {
                                query_alias_status_on_handle(cmd_handle, ev_cmd_r, ev_cmd_w)
                            })
                        } else {
                            None // Host write currently in progress; skip this 150 ms tick
                        }
                    };
                    if let Some(opt_muted) = polled {
                        match opt_muted {
                            Some(muted) => {
                                consecutive_poll_fails = 0;
                                dispatch_physical_mute_change(muted, false, &on_mute_changed);
                            }
                            None => {
                                consecutive_poll_fails = consecutive_poll_fails.saturating_add(1);
                                if consecutive_poll_fails >= 4 {
                                    // Device disconnected or USB suspended; reopen handles
                                    break;
                                }
                            }
                        }
                    }
                }

                unsafe {
                    if let Some((evt_h, evt_ev)) = evt_pair {
                        if evt_pending {
                            let _ = CancelIoEx(evt_h, Some(&evt_ov));
                            let mut dummy = 0u32;
                            let _ = GetOverlappedResult(evt_h, &evt_ov, &mut dummy, true);
                        }
                        let _ = CloseHandle(evt_ev);
                        let _ = CloseHandle(evt_h);
                    }
                    let _ = CloseHandle(ev_cmd_w);
                    let _ = CloseHandle(ev_cmd_r);
                    let _ = CloseHandle(cmd_handle);
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }

    pub fn spawn_alias_mute_listener(on_mute_changed: impl Fn(bool) + Send + 'static) {
        spawn_alias_mute_listener_with_reconnect(on_mute_changed, || {});
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn get_alias_hardware_mute() -> Option<bool> {
        None
    }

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
    get_alias_hardware_mute, has_alias_hid_device, read_alias_event_once, set_alias_hardware_mute,
    spawn_alias_mute_listener, spawn_alias_mute_listener_with_reconnect,
};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn test_detect_alias_hid_interface_readonly() {
        let detected = has_alias_hid_device();
        println!("SteelSeries Alias HID command interface (0xFFC0) detected: {detected}");
        if detected {
            let live_muted = get_alias_hardware_mute();
            println!("SteelSeries Alias live hardware mute (CMD 0x20): {live_muted:?}");
            assert!(
                live_muted.is_some(),
                "Expected CMD 0x20 status query to return live Alias mute state"
            );
        }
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
