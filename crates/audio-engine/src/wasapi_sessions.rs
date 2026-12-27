use std::collections::HashMap;
use serde::{Deserialize, Serialize};

use crate::protocol::{AutoRouteConfig, ChannelId, NUM_CHANNELS};

fn default_trim_volume() -> f32 {
    1.0
}

/// Live linear stereo peak snapshot sampled from Windows WASAPI (`IAudioMeterInformation`)
/// for active routed playback apps, default microphone capture, and master output endpoints.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsPeakSnapshot {
    pub channels_l: [f32; NUM_CHANNELS],
    pub channels_r: [f32; NUM_CHANNELS],
    pub master_l: f32,
    pub master_r: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionKind {
    Playback,
    Capture,
}

/// Represents a running OS audio session discovered via Windows WASAPI (`IAudioSessionManager2`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppAudioSession {
    pub pid: u32,
    #[serde(default)]
    pub all_pids: Vec<u32>,
    /// Friendly names of Windows render endpoints where this session is currently `AudioSessionStateActive`.
    #[serde(default)]
    pub active_endpoints: Vec<String>,
    /// Full executable image path (used for smart game-folder auto-routing).
    #[serde(default)]
    pub exe_path: String,
    pub process_name: String,
    pub display_name: String,
    pub kind: SessionKind,
    pub is_active: bool,
    pub volume: f32,
    pub muted: bool,
    #[serde(default = "default_trim_volume")]
    pub trim_volume: f32,
    #[serde(default)]
    pub trim_muted: bool,
    pub peak: f32,
    pub assigned_channel: Option<ChannelId>,
}

/// Desired effective gain (0.0..=1.0), mute, stereo pan balance, and per-app trims
/// to sync onto Windows playback sessions.
#[derive(Debug, Clone)]
pub struct ChannelSessionTargets {
    pub gains: [f32; 5],
    pub mutes: [bool; 5],
    pub pans_l: [f32; 5],
    pub pans_r: [f32; 5],
    pub master_gain: f32,
    pub master_mute: bool,
    /// Lowercase `process_name` -> `(trim_volume 0.0..=1.0, trim_muted)`
    pub app_trims: HashMap<String, (f32, bool)>,
}

#[cfg(windows)]
mod imp {
    use std::collections::HashMap;
    use std::path::Path;

    use windows::core::{GUID, Interface, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, S_OK};
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eMultimedia, eRender, AudioSessionStateActive,
        AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2,
        IChannelAudioVolume, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
        DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    use super::{AppAudioSession, ChannelSessionTargets, SessionKind, WindowsPeakSnapshot};
    use crate::policy_config::is_virtual_audio_device_name;
    use crate::protocol::ChannelId;

    const EXCLUDED_PROCESSES: &[&str] = &[
        "audiodg.exe",
        "steelseriessonar.exe",
        "steelseriesggclient.exe",
        "steelseriescapturesvc.exe",
        "steelseriesengine.exe",
        "steelseriesprism.exe",
        "steelseriescvgamesense.exe",
        "systemsettings.exe",
        "searchapp.exe",
        "rundll32.exe",
        "audiomix.exe",
    ];

    /// Windows 11 cross-process notification / alert audio session GUIDs (used by WpnUserService /
    /// Windows Toast Notifications like desktop banner chimes). Syncing these via
    /// `IAudioSessionManager::GetSimpleAudioVolume(&guid, 1)` persists the channel volume even
    /// before a short-lived toast notification sound plays.
    const WIN11_NOTIFICATION_SESSION_GUIDS: [GUID; 6] = [
        GUID::from_u128(0x1E8A0100_A28B_41C0_9BAF_328F7BEF863A),
        GUID::from_u128(0x1E8A0200_A28B_41C0_9BAF_328F7BEF863A),
        GUID::from_u128(0x1E8A0300_A28B_41C0_9BAF_328F7BEF863A),
        GUID::from_u128(0x1E8A0400_A28B_41C0_9BAF_328F7BEF863A),
        GUID::from_u128(0x1E8A0500_A28B_41C0_9BAF_328F7BEF863A),
        GUID::from_u128(0x1E8A0600_A28B_41C0_9BAF_328F7BEF863A),
    ];

    unsafe fn pwstr_to_string_and_free(p: PWSTR) -> String {
        if p.0.is_null() {
            return String::new();
        }
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const core::ffi::c_void));
        s
    }

    fn is_windows_toast_host(proc_lower: &str) -> bool {
        proc_lower == "shellexperiencehost.exe"
    }

    fn is_discord_binary(proc_lower: &str) -> bool {
        matches!(
            proc_lower,
            "discord.exe" | "discordptb.exe" | "discordcanary.exe"
        )
    }

    #[repr(C)]
    struct UnicodeString {
        length: u16,
        maximum_length: u16,
        buffer: *const u16,
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationProcess(
            process_handle: HANDLE,
            process_information_class: u32,
            process_information: *mut core::ffi::c_void,
            process_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
    }

    /// Reads a process's command line via `NtQueryInformationProcess(ProcessCommandLineInformation = 60)`
    /// using only `PROCESS_QUERY_LIMITED_INFORMATION` (works non-admin on Windows 8.1/10/11).
    pub(super) fn process_command_line_from_pid(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return None;
            };
            let mut buf = vec![0u8; 4096];
            let mut ret_len: u32 = 0;
            let mut status = NtQueryInformationProcess(
                handle,
                60, // ProcessCommandLineInformation
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                buf.len() as u32,
                &mut ret_len,
            );
            // STATUS_INFO_LENGTH_MISMATCH (0xC0000004) or STATUS_BUFFER_TOO_SMALL (0xC0000023)
            if status < 0 && ret_len as usize > buf.len() && (ret_len as usize) <= 65536 {
                buf.resize(ret_len as usize, 0);
                status = NtQueryInformationProcess(
                    handle,
                    60,
                    buf.as_mut_ptr() as *mut core::ffi::c_void,
                    buf.len() as u32,
                    &mut ret_len,
                );
            }
            let _ = CloseHandle(handle);

            if status < 0 || buf.len() < core::mem::size_of::<UnicodeString>() {
                return None;
            }
            let us = &*(buf.as_ptr() as *const UnicodeString);
            if us.buffer.is_null() || us.length == 0 {
                return None;
            }
            let char_len = (us.length as usize) / 2;
            let slice = core::slice::from_raw_parts(us.buffer, char_len);
            Some(String::from_utf16_lossy(slice))
        }
    }

    /// Splits Discord playback sessions into two independent logical apps:
    /// - Chromium's `audio.mojom.AudioService` utility PID -> `"Discord (Media)"` (chat videos, clips, UI/notification pings)
    /// - Native `discord_voice.node` renderer/main PID -> `"Discord (Voice)"` (voice chat)
    pub(super) fn classify_discord_playback_role(
        pid: u32,
        proc_lower: &str,
    ) -> Option<(&'static str, &'static str)> {
        if !is_discord_binary(proc_lower) {
            return None;
        }
        let cmd_lower = process_command_line_from_pid(pid)
            .unwrap_or_default()
            .to_ascii_lowercase();
        if cmd_lower.contains("audio.mojom.audioservice")
            || cmd_lower.contains("--type=utility")
        {
            Some(("Discord (Media)", "Discord (Videos & Pings)"))
        } else {
            Some(("Discord (Voice)", "Discord (Voice)"))
        }
    }

    fn resolve_playback_route(
        routes: &HashMap<String, ChannelId>,
        proc_lower: &str,
    ) -> Option<ChannelId> {
        if let Some(&ch) = routes.get(proc_lower) {
            return Some(ch);
        }
        if proc_lower == "discord (voice)" {
            return routes.get("discord.exe").copied();
        }
        None
    }

    struct ComGuard(bool);

    impl ComGuard {
        fn init() -> Self {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            Self(hr.is_ok())
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Fallback parser for elevated / anti-cheat-protected processes where `OpenProcess` is denied:
    /// Windows WASAPI `GetSessionIdentifier()` still embeds the full NT image path, e.g.:
    /// `{0.0.0.00000000}.{dev-guid}|\Device\HarddiskVolume3\Games\SilverPalace\Game.exe%b{...}`
    pub(super) fn parse_process_info_from_session_id(sid: &str) -> Option<(String, String)> {
        let after_pipe = sid.split_once('|')?.1;
        let path_part = match after_pipe.find("%b").or_else(|| after_pipe.find("%B")) {
            Some(idx) => &after_pipe[..idx],
            None => after_pipe,
        }
        .trim();
        if path_part.is_empty() || path_part.starts_with('#') || path_part.starts_with('{') {
            return None;
        }
        let file_name = path_part
            .rsplit(['\\', '/'])
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#') && !s.starts_with('{'))?;
        Some((file_name.to_string(), path_part.to_string()))
    }

    fn process_info_from_pid(pid: u32, sid: &str) -> (String, String) {
        if pid == 0 {
            return ("System Sounds".to_string(), String::new());
        }
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 512];
                let mut size = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut size,
                );
                let _ = CloseHandle(handle);
                if ok.is_ok() && size > 0 {
                    let full = String::from_utf16_lossy(&buf[..size as usize]);
                    let name = Path::new(&full)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&full)
                        .to_string();
                    return (name, full);
                }
            }
        }
        if let Some(parsed) = parse_process_info_from_session_id(sid) {
            return parsed;
        }
        (format!("PID {pid}"), String::new())
    }

    fn process_name_from_pid(pid: u32, sid: &str) -> String {
        process_info_from_pid(pid, sid).0
    }

    fn pretty_name(process_name: &str, raw_display: &str) -> String {
        let trimmed = raw_display.trim();
        if !trimmed.is_empty() && !trimmed.starts_with('@') && !trimmed.contains('%') {
            return trimmed.to_string();
        }
        process_name
            .strip_suffix(".exe")
            .or_else(|| process_name.strip_suffix(".EXE"))
            .unwrap_or(process_name)
            .to_string()
    }

    fn is_excluded(process_name: &str) -> bool {
        let lower = process_name.to_ascii_lowercase();
        EXCLUDED_PROCESSES.iter().any(|&ex| ex == lower)
    }

    unsafe fn scan_flow(
        enumerator: &IMMDeviceEnumerator,
        flow: windows::Win32::Media::Audio::EDataFlow,
        kind: SessionKind,
        my_pid: u32,
        routes: &HashMap<String, ChannelId>,
        targets: Option<&ChannelSessionTargets>,
        out: &mut Vec<AppAudioSession>,
    ) {
        let Ok(collection) = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
            return;
        };
        let dev_count = collection.GetCount().unwrap_or(0);

        for d_idx in 0..dev_count {
            let Ok(device) = collection.Item(d_idx) else {
                continue;
            };
            let device_name = if kind == SessionKind::Playback {
                device
                    .OpenPropertyStore(STGM_READ)
                    .ok()
                    .and_then(|st| st.GetValue(&PKEY_Device_FriendlyName).ok())
                    .map(|v| v.to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };

            // Pre-sync Windows 11 cross-process toast notification / alert session GUIDs
            // so short-lived notification chimes immediately obey System Sounds' channel (AUX)
            // from millisecond zero rather than blasting at 100%.
            if kind == SessionKind::Playback {
                if let Some(tgt) = targets {
                    let (base_vol, base_mute) = match routes.get("system sounds").copied() {
                        Some(ch) => (tgt.gains[ch.index()].clamp(0.0, 1.0), tgt.mutes[ch.index()]),
                        None => (tgt.master_gain.clamp(0.0, 1.0), tgt.master_mute),
                    };
                    let (trim_vol, trim_mute) = tgt
                        .app_trims
                        .get("system sounds")
                        .copied()
                        .unwrap_or((1.0, false));
                    let sys_vol = (base_vol * trim_vol.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                    let sys_mute = base_mute || trim_mute;
                    for guid in &WIN11_NOTIFICATION_SESSION_GUIDS {
                        if let Ok(sv) = manager.GetSimpleAudioVolume(Some(guid), 1) {
                            let _ = sv.SetMasterVolume(sys_vol, std::ptr::null());
                            let _ = sv.SetMute(sys_mute, std::ptr::null());
                        }
                    }
                }
            }

            let Ok(session_enum) = manager.GetSessionEnumerator() else {
                continue;
            };

            let count = session_enum.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(ctrl) = session_enum.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };

                let state = ctrl.GetState().unwrap_or(AudioSessionStateExpired);
                if state == AudioSessionStateExpired {
                    continue;
                }
                let is_active = state == AudioSessionStateActive;

                let pid = ctrl2.GetProcessId().unwrap_or(0);
                let sid_str = ctrl2
                    .GetSessionIdentifier()
                    .ok()
                    .map(|p| pwstr_to_string_and_free(p))
                    .unwrap_or_default();
                let is_cross_process_sys = kind == SessionKind::Playback && sid_str.contains("|#");
                let is_system_sounds = kind == SessionKind::Playback
                    && (ctrl2.IsSystemSoundsSession() == S_OK || pid == 0 || is_cross_process_sys);
                if (!is_system_sounds && pid == 0) || pid == my_pid {
                    continue;
                }

                let (process_name, display_name, exe_path) = if is_system_sounds {
                    (
                        "System Sounds".to_string(),
                        "System Sounds".to_string(),
                        String::new(),
                    )
                } else {
                    let (pname, full_path) = process_info_from_pid(pid, &sid_str);
                    let pname_lower = pname.to_ascii_lowercase();
                    if is_windows_toast_host(&pname_lower) && kind == SessionKind::Playback {
                        (
                            "System Sounds".to_string(),
                            "System Sounds".to_string(),
                            full_path,
                        )
                    } else if kind == SessionKind::Playback
                        && is_discord_binary(&pname_lower)
                    {
                        let (role_proc, role_disp) =
                            classify_discord_playback_role(pid, &pname_lower)
                                .unwrap_or(("Discord (Voice)", "Discord (Voice)"));
                        (role_proc.to_string(), role_disp.to_string(), full_path)
                    } else {
                        if is_excluded(&pname) {
                            continue;
                        }
                        let raw_display = ctrl
                            .GetDisplayName()
                            .ok()
                            .map(|p| pwstr_to_string_and_free(p))
                            .unwrap_or_default();
                        let dname = pretty_name(&pname, &raw_display);
                        (pname, dname, full_path)
                    }
                };

                let proc_lower = process_name.to_ascii_lowercase();
                let assigned_channel = match kind {
                    SessionKind::Capture => Some(ChannelId::Mic),
                    SessionKind::Playback => resolve_playback_route(routes, &proc_lower),
                };

                let (trim_volume, trim_muted) = if kind == SessionKind::Playback {
                    targets
                        .and_then(|t| t.app_trims.get(&proc_lower).copied())
                        .map(|(v, m)| (v.clamp(0.0, 1.0), m))
                        .unwrap_or((1.0, false))
                } else {
                    (1.0, false)
                };

                let mut volume = 1.0_f32;
                let mut muted = false;

                if let Ok(simple_vol) = ctrl.cast::<ISimpleAudioVolume>() {
                    if kind == SessionKind::Playback {
                        if let Some(tgt) = targets {
                            let (base_vol, base_mute) = match assigned_channel {
                                Some(ch) => (tgt.gains[ch.index()].clamp(0.0, 1.0), tgt.mutes[ch.index()]),
                                None => (tgt.master_gain.clamp(0.0, 1.0), tgt.master_mute),
                            };
                            let desired_vol = (base_vol * trim_volume).clamp(0.0, 1.0);
                            let desired_mute = base_mute || trim_muted;
                            let _ = simple_vol.SetMasterVolume(desired_vol, std::ptr::null());
                            let _ = simple_vol.SetMute(desired_mute, std::ptr::null());
                        }
                    }
                    volume = simple_vol.GetMasterVolume().unwrap_or(1.0);
                    muted = simple_vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                }

                // Sync stereo L/R Pan balance onto routed Windows playback sessions (and reset
                // to centered 1.0/1.0 when unassigned so previously panned apps don't stay lopsided).
                if kind == SessionKind::Playback {
                    if let Some(tgt) = targets {
                        if let Ok(chan_vol) = ctrl.cast::<IChannelAudioVolume>() {
                            let ch_count = chan_vol.GetChannelCount().unwrap_or(0);
                            if ch_count >= 2 {
                                let (pl, pr) = match assigned_channel {
                                    Some(ch) => (
                                        tgt.pans_l[ch.index()].clamp(0.0, 1.0),
                                        tgt.pans_r[ch.index()].clamp(0.0, 1.0),
                                    ),
                                    None => (1.0, 1.0),
                                };
                                let _ = chan_vol.SetChannelVolume(0, pl, std::ptr::null());
                                let _ = chan_vol.SetChannelVolume(1, pr, std::ptr::null());
                            }
                        }
                    }
                }

                let peak = ctrl
                    .cast::<IAudioMeterInformation>()
                    .ok()
                    .and_then(|m| m.GetPeakValue().ok())
                    .unwrap_or(0.0);

                out.push(AppAudioSession {
                    pid,
                    all_pids: vec![pid],
                    active_endpoints: if is_active && !device_name.is_empty() {
                        vec![device_name.clone()]
                    } else {
                        Vec::new()
                    },
                    exe_path,
                    process_name,
                    display_name,
                    kind,
                    is_active,
                    volume,
                    muted,
                    trim_volume,
                    trim_muted,
                    peak,
                    assigned_channel,
                });
            }
        }
    }

    pub fn enumerate_and_sync(
        routes: &HashMap<String, ChannelId>,
        targets: Option<&ChannelSessionTargets>,
    ) -> Vec<AppAudioSession> {
        let _com = ComGuard::init();
        let my_pid = std::process::id();
        let mut sessions = Vec::new();

        unsafe {
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return sessions;
            };

            // Scan ALL active playback (render) AND microphone (capture) endpoints
            scan_flow(
                &enumerator,
                eRender,
                SessionKind::Playback,
                my_pid,
                routes,
                targets,
                &mut sessions,
            );
            scan_flow(
                &enumerator,
                eCapture,
                SessionKind::Capture,
                my_pid,
                routes,
                None,
                &mut sessions,
            );
        }

        // Deduplicate by (lowercase process_name, session kind) while preserving ALL PIDs for multi-process apps
        let mut dedup: HashMap<(String, SessionKind), AppAudioSession> = HashMap::new();
        for s in sessions {
            let key = (s.process_name.to_ascii_lowercase(), s.kind);
            match dedup.get_mut(&key) {
                Some(existing) => {
                    if !existing.all_pids.contains(&s.pid) {
                        existing.all_pids.push(s.pid);
                    }
                    for ep in s.active_endpoints {
                        if !existing
                            .active_endpoints
                            .iter()
                            .any(|e| e.eq_ignore_ascii_case(&ep))
                        {
                            existing.active_endpoints.push(ep);
                        }
                    }
                    if existing.exe_path.is_empty() && !s.exe_path.is_empty() {
                        existing.exe_path = s.exe_path;
                    }
                    if s.is_active {
                        existing.is_active = true;
                    }
                    if s.peak > existing.peak {
                        existing.peak = s.peak;
                    }
                }
                None => {
                    dedup.insert(key, s);
                }
            }
        }

        let mut list: Vec<AppAudioSession> = dedup.into_values().collect();
        // Deterministic, stable sort so rows never jump or flip-flop across polls:
        // alphabetical by display name, then process name, then Playback before Capture.
        list.sort_by(|a, b| {
            let kind_rank = |k: SessionKind| match k {
                SessionKind::Playback => 0u8,
                SessionKind::Capture => 1u8,
            };
            a.display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase())
                .then_with(|| {
                    a.process_name
                        .to_ascii_lowercase()
                        .cmp(&b.process_name.to_ascii_lowercase())
                })
                .then_with(|| kind_rank(a.kind).cmp(&kind_rank(b.kind)))
        });
        list
    }

    unsafe fn read_meter_lr(meter: &IAudioMeterInformation) -> (f32, f32) {
        let ch_count = meter.GetMeteringChannelCount().unwrap_or(0) as usize;
        if (2..=16).contains(&ch_count) {
            let mut peaks = [0.0_f32; 16];
            if meter.GetChannelsPeakValues(&mut peaks[..ch_count]).is_ok() {
                return (peaks[0].clamp(0.0, 2.0), peaks[1].clamp(0.0, 2.0));
            }
        }
        let p = meter.GetPeakValue().unwrap_or(0.0).clamp(0.0, 2.0);
        (p, p)
    }

    fn approx_eq_peak(a: f32, b: f32, rel_tol: f32) -> bool {
        let scale = a.abs().max(b.abs()).max(1e-5);
        (a - b).abs() <= scale * rel_tol + 1e-4
    }

    /// Processes known to open WASAPI Loopback (`AUDCLNT_STREAMFLAGS_LOOPBACK`) streams on render
    /// endpoints for acoustic echo cancellation or screen-share audio capture.
    fn is_loopback_capable_app(proc_lower: &str) -> bool {
        matches!(
            proc_lower,
            "discord.exe"
                | "discordptb.exe"
                | "discordcanary.exe"
                | "discord (voice)"
                | "discord (media)"
                | "teams.exe"
                | "ms-teams.exe"
                | "zoom.exe"
                | "obs64.exe"
                | "obs32.exe"
                | "streamlabs obs.exe"
        )
    }

    struct RawSessionPeak {
        ch: ChannelId,
        proc_lower: String,
        raw_l: f32,
        raw_r: f32,
        vol: f32,
        pan_l: f32,
        pan_r: f32,
        muted: bool,
    }

    /// Lightweight non-real-time WASAPI peak sampler with PID->process-name caching so
    /// 30 Hz VU metering across all routed Windows apps, Mic, and Master Bus has minimal CPU overhead.
    pub struct WindowsMeterSampler {
        pid_cache: HashMap<u32, String>,
        my_pid: u32,
        sample_count: u64,
    }

    impl WindowsMeterSampler {
        pub fn new() -> Self {
            Self {
                pid_cache: HashMap::new(),
                my_pid: std::process::id(),
                sample_count: 0,
            }
        }

        pub fn sample(
            &mut self,
            routes: &HashMap<String, ChannelId>,
            mic_device: Option<&str>,
        ) -> WindowsPeakSnapshot {
            self.sample_filtered(routes, mic_device, true)
        }

        pub fn sample_filtered(
            &mut self,
            routes: &HashMap<String, ChannelId>,
            mic_device: Option<&str>,
            sample_playback: bool,
        ) -> WindowsPeakSnapshot {
            let _com = ComGuard::init();
            let mut snap = WindowsPeakSnapshot::default();
            self.sample_count = self.sample_count.wrapping_add(1);
            // Periodically prune PID cache so long-running sessions stay bounded
            if self.sample_count % 900 == 0 && self.pid_cache.len() > 256 {
                self.pid_cache.clear();
            }

            unsafe {
                let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                else {
                    return snap;
                };

                // 1. Active render endpoints: Master peak + per-session routed channel peaks
                //    Skipped completely in Native Virtual Speakers mode where MixerGraph supplies exact post-DSP peaks!
                if sample_playback {
                    if let Ok(render_col) =
                        enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                    {
                    let dev_count = render_col.GetCount().unwrap_or(0);
                    let mut dev_sessions: Vec<RawSessionPeak> = Vec::with_capacity(8);
                    for d_idx in 0..dev_count {
                        let Ok(device) = render_col.Item(d_idx) else {
                            continue;
                        };

                        // Endpoint-level master peak (stereo L/R)
                        let (ep_l, ep_r) = device
                            .Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)
                            .ok()
                            .map(|meter| read_meter_lr(&meter))
                            .unwrap_or((0.0, 0.0));
                        snap.master_l = snap.master_l.max(ep_l);
                        snap.master_r = snap.master_r.max(ep_r);

                        // Collect active routed session meters on this render endpoint
                        let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                        else {
                            continue;
                        };
                        let Ok(session_enum) = manager.GetSessionEnumerator() else {
                            continue;
                        };
                        dev_sessions.clear();
                        let count = session_enum.GetCount().unwrap_or(0);
                        for i in 0..count {
                            let Ok(ctrl) = session_enum.GetSession(i) else {
                                continue;
                            };
                            if ctrl.GetState().unwrap_or(AudioSessionStateExpired)
                                != AudioSessionStateActive
                            {
                                continue;
                            }
                            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                                continue;
                            };
                            let pid = ctrl2.GetProcessId().unwrap_or(0);
                            if pid == self.my_pid {
                                continue;
                            }
                            let sid_str = ctrl2
                                .GetSessionIdentifier()
                                .ok()
                                .map(|p| pwstr_to_string_and_free(p))
                                .unwrap_or_default();
                            let is_sys = ctrl2.IsSystemSoundsSession() == S_OK
                                || pid == 0
                                || sid_str.contains("|#");
                            let (ch, proc_lower) = if is_sys {
                                let Some(&c) = routes.get("system sounds") else {
                                    continue;
                                };
                                (c, "system sounds".to_string())
                            } else {
                                let name = self.pid_cache.entry(pid).or_insert_with(|| {
                                    let raw =
                                        process_name_from_pid(pid, &sid_str).to_ascii_lowercase();
                                    if is_windows_toast_host(&raw) {
                                        "system sounds".to_string()
                                    } else if let Some((role_proc, _)) =
                                        classify_discord_playback_role(pid, &raw)
                                    {
                                        role_proc.to_ascii_lowercase()
                                    } else {
                                        raw
                                    }
                                });
                                let Some(c) = resolve_playback_route(routes, name.as_str()) else {
                                    continue;
                                };
                                (c, name.clone())
                            };
                            let (vol, muted) = ctrl
                                .cast::<ISimpleAudioVolume>()
                                .ok()
                                .map(|sv| {
                                    (
                                        sv.GetMasterVolume().unwrap_or(1.0).clamp(0.0, 1.0),
                                        sv.GetMute().map(|b| b.as_bool()).unwrap_or(false),
                                    )
                                })
                                .unwrap_or((1.0, false));
                            let (pan_l, pan_r) = ctrl
                                .cast::<IChannelAudioVolume>()
                                .ok()
                                .and_then(|cv| {
                                    if cv.GetChannelCount().unwrap_or(0) >= 2 {
                                        Some((
                                            cv.GetChannelVolume(0).unwrap_or(1.0).clamp(0.0, 1.0),
                                            cv.GetChannelVolume(1).unwrap_or(1.0).clamp(0.0, 1.0),
                                        ))
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or((1.0, 1.0));
                            let (raw_l, raw_r) = ctrl
                                .cast::<IAudioMeterInformation>()
                                .ok()
                                .map(|meter| read_meter_lr(&meter))
                                .unwrap_or((0.0, 0.0));
                            dev_sessions.push(RawSessionPeak {
                                ch,
                                proc_lower,
                                raw_l,
                                raw_r,
                                vol,
                                pan_l,
                                pan_r,
                                muted,
                            });
                        }

                        // Filter out WASAPI Loopback mirror sessions (e.g. Discord Echo Cancellation /
                        // Go Live loopback on eRender, whose meter reports `EP * vol * pan` even when
                        // Discord itself is silent) before committing post-fader channel peaks.
                        let ep_peak = ep_l.max(ep_r);
                        for s in &dev_sessions {
                            if s.muted || s.vol <= 0.0 || (s.raw_l <= 1e-6 && s.raw_r <= 1e-6) {
                                continue;
                            }
                            if ep_peak > 1e-5 {
                                let exp_l = ep_l * s.vol * s.pan_l;
                                let exp_r = ep_r * s.vol * s.pan_r;
                                let mirrors_ep = approx_eq_peak(s.raw_l, exp_l, 0.05)
                                    && approx_eq_peak(s.raw_r, exp_r, 0.05);
                                if mirrors_ep {
                                    let other_explains_ep = dev_sessions.iter().any(|o| {
                                        o.ch != s.ch
                                            && !o.muted
                                            && o.vol > 0.0
                                            && ((approx_eq_peak(o.raw_l, ep_l, 0.05)
                                                && approx_eq_peak(o.raw_r, ep_r, 0.05))
                                                || (approx_eq_peak(o.raw_l * o.vol * o.pan_l, ep_l, 0.05)
                                                    && approx_eq_peak(
                                                        o.raw_r * o.vol * o.pan_r,
                                                        ep_r,
                                                        0.05,
                                                    )))
                                    });
                                    let is_loopback_echo = other_explains_ep
                                        && (s.vol < 0.96 || is_loopback_capable_app(&s.proc_lower));
                                    if is_loopback_echo {
                                        continue;
                                    }
                                }
                            }
                            let idx = s.ch.index();
                            snap.channels_l[idx] =
                                snap.channels_l[idx].max(s.raw_l * s.vol * s.pan_l);
                            snap.channels_r[idx] =
                                snap.channels_r[idx].max(s.raw_r * s.vol * s.pan_r);
                        }
                    }
                    }
                }

                // 2. Selected physical microphone capture endpoint for MIC VU meter
                // (never meter a Virtual Cable capture endpoint even if Windows temporarily set one as default!)
                let mut target_cap_dev = None;
                let wanted = mic_device
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty());

                // When an explicit mic is selected, search active capture endpoints for it first.
                if let Some(ref w) = wanted {
                    if let Ok(cap_col) =
                        enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
                    {
                        let count = cap_col.GetCount().unwrap_or(0);
                        for i in 0..count {
                            let Ok(dev) = cap_col.Item(i) else {
                                continue;
                            };
                            let name = dev
                                .OpenPropertyStore(STGM_READ)
                                .ok()
                                .and_then(|st| st.GetValue(&PKEY_Device_FriendlyName).ok())
                                .map(|v| v.to_string())
                                .unwrap_or_default();
                            let n_low = name.to_ascii_lowercase();
                            if n_low == *w || n_low.contains(w) || w.contains(&n_low) {
                                target_cap_dev = Some(dev);
                                break;
                            }
                        }
                    }
                }

                // For Default Microphone (wanted == None) or fallback if saved mic is unplugged,
                // prefer Windows' actual Default Communications / Default Multimedia capture mic.
                if target_cap_dev.is_none() {
                    if let Ok(def_dev) = enumerator
                        .GetDefaultAudioEndpoint(eCapture, eCommunications)
                        .or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eMultimedia))
                    {
                        let def_name = def_dev
                            .OpenPropertyStore(STGM_READ)
                            .ok()
                            .and_then(|st| st.GetValue(&PKEY_Device_FriendlyName).ok())
                            .map(|v| v.to_string())
                            .unwrap_or_default();
                        if !is_virtual_audio_device_name(&def_name) {
                            target_cap_dev = Some(def_dev);
                        }
                    }
                }

                // Final fallback: first non-virtual physical capture device
                if target_cap_dev.is_none() {
                    if let Ok(cap_col) =
                        enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
                    {
                        let count = cap_col.GetCount().unwrap_or(0);
                        for i in 0..count {
                            let Ok(dev) = cap_col.Item(i) else {
                                continue;
                            };
                            let name = dev
                                .OpenPropertyStore(STGM_READ)
                                .ok()
                                .and_then(|st| st.GetValue(&PKEY_Device_FriendlyName).ok())
                                .map(|v| v.to_string())
                                .unwrap_or_default();
                            if !name.is_empty() && !is_virtual_audio_device_name(&name) {
                                target_cap_dev = Some(dev);
                                break;
                            }
                        }
                    }
                }
                if let Some(cap_dev) = target_cap_dev {
                    if let Ok(meter) = cap_dev.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None) {
                        let (cl, cr) = read_meter_lr(&meter);
                        let mic_idx = ChannelId::Mic.index();
                        snap.channels_l[mic_idx] = snap.channels_l[mic_idx].max(cl);
                        snap.channels_r[mic_idx] = snap.channels_r[mic_idx].max(cr);
                    }
                }
            }

            snap
        }
    }

    impl Default for WindowsMeterSampler {
        fn default() -> Self {
            Self::new()
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::collections::HashMap;

    use super::{AppAudioSession, ChannelSessionTargets, WindowsPeakSnapshot};
    use crate::protocol::ChannelId;

    pub fn enumerate_and_sync(
        _routes: &HashMap<String, ChannelId>,
        _targets: Option<&ChannelSessionTargets>,
    ) -> Vec<AppAudioSession> {
        Vec::new()
    }

    #[derive(Default)]
    pub struct WindowsMeterSampler;

    impl WindowsMeterSampler {
        pub fn new() -> Self {
            Self
        }

        pub fn sample(
            &mut self,
            _routes: &HashMap<String, ChannelId>,
            _mic_device: Option<&str>,
        ) -> WindowsPeakSnapshot {
            WindowsPeakSnapshot::default()
        }

        pub fn sample_filtered(
            &mut self,
            _routes: &HashMap<String, ChannelId>,
            _mic_device: Option<&str>,
            _sample_playback: bool,
        ) -> WindowsPeakSnapshot {
            WindowsPeakSnapshot::default()
        }
    }
}

pub use imp::{enumerate_and_sync, WindowsMeterSampler};

/// Pure heuristic classifier for **Smart Auto-Route** rules.
/// Inspects a newly discovered unassigned playback session's `process_name` and full `exe_path`
/// and maps known voice/comms apps to `Chat`, browsers/music players to `Media`, and games
/// (installed under Steam/Epic/Riot/Battle.net/XboxGames/GOG/EA/Ubisoft/Rockstar or matching
/// common game binaries) to `Game`.
pub fn classify_smart_auto_route(
    process_name: &str,
    exe_path: &str,
    cfg: &AutoRouteConfig,
) -> Option<ChannelId> {
    if !cfg.enabled {
        return None;
    }
    let proc_l = process_name.trim().to_ascii_lowercase();
    let path_l = exe_path.trim().to_ascii_lowercase().replace('/', "\\");

    if proc_l.is_empty() || proc_l == "system sounds" {
        return None;
    }

    // 1. Voice & Comms -> CHAT
    if cfg.auto_chat {
        const CHAT_EXACT: &[&str] = &[
            "discord (voice)",
            "ts3client_win64.exe",
            "ts3client_win32.exe",
            "teamspeak.exe",
            "mumble.exe",
            "zoom.exe",
            "ms-teams.exe",
            "teams.exe",
            "slack.exe",
            "skype.exe",
            "guilded.exe",
            "ventrilo.exe",
            "element.exe",
            "telegram.exe",
            "whatsapp.exe",
            "signal.exe",
            "ciscocollabhost.exe",
            "webexmta.exe",
        ];
        if CHAT_EXACT.contains(&proc_l.as_str()) {
            return Some(ChannelId::Chat);
        }
    }

    // 2. Browsers & Media/Music Players -> MEDIA
    if cfg.auto_media {
        const MEDIA_EXACT: &[&str] = &[
            "discord (media)",
            "chrome.exe",
            "firefox.exe",
            "msedge.exe",
            "brave.exe",
            "opera.exe",
            "opera_gx.exe",
            "vivaldi.exe",
            "waterfox.exe",
            "librewolf.exe",
            "zen.exe",
            "arc.exe",
            "spotify.exe",
            "youtube-music-desktop-app.exe",
            "applemusic.exe",
            "itunes.exe",
            "tidal.exe",
            "vlc.exe",
            "mpv.exe",
            "mpc-hc64.exe",
            "mpc-hc.exe",
            "mpc-be64.exe",
            "foobar2000.exe",
            "musicbee.exe",
            "winamp.exe",
            "plex.exe",
            "plexamp.exe",
            "cider.exe",
            "amazon music.exe",
            "deezer.exe",
            "qobuz.exe",
        ];
        if MEDIA_EXACT.contains(&proc_l.as_str()) {
            return Some(ChannelId::Media);
        }
    }

    // 3. Games -> GAME (game library install paths + Unreal/known game binaries)
    if cfg.auto_games {
        const NON_GAME_STEAM_UTILS: &[&str] = &[
            "steamwebhelper.exe",
            "wallpaper32.exe",
            "wallpaper64.exe",
            "losslessscaling.exe",
            "soundpad.exe",
            "obs64.exe",
            "obs32.exe",
            "blender.exe",
            "aseprite.exe",
        ];
        if NON_GAME_STEAM_UTILS.contains(&proc_l.as_str()) {
            return None;
        }

        const GAME_PATH_MARKERS: &[&str] = &[
            "\\steamapps\\common\\",
            "\\epic games\\",
            "\\riot games\\",
            "\\battle.net\\",
            "\\xboxgames\\",
            "\\gog galaxy\\games\\",
            "\\gog games\\",
            "\\ea games\\",
            "\\origin games\\",
            "\\ubisoft game launcher\\games\\",
            "\\rockstar games\\",
            "\\blizzard\\",
            "\\hoyogame\\",
            "\\mihoyo\\",
            "\\curseforge\\minecraft\\",
            "\\prismlauncher\\",
            "\\modrinthapp\\",
        ];
        if !path_l.is_empty() && GAME_PATH_MARKERS.iter().any(|m| path_l.contains(m)) {
            return Some(ChannelId::Game);
        }

        if proc_l.ends_with("-win64-shipping.exe")
            || proc_l.ends_with("-win32-shipping.exe")
            || matches!(
                proc_l.as_str(),
                "robloxplayerbeta.exe"
                    | "minecraft.windows.exe"
                    | "valorant-win64-shipping.exe"
                    | "league of legends.exe"
                    | "overwatch.exe"
                    | "cs2.exe"
                    | "dota2.exe"
                    | "fortniteclient-win64-shipping.exe"
                    | "r5apex.exe"
                    | "r5apex_dx12.exe"
                    | "eldenring.exe"
                    | "genshinimpact.exe"
                    | "starrail.exe"
                    | "helldivers2.exe"
                    | "destiny2.exe"
                    | "cod.exe"
                    | "wow.exe"
                    | "wowclassic.exe"
                    | "ffxiv_dx11.exe"
                    | "pathofexilesteam.exe"
                    | "pathofexile.exe"
                    | "escapefromtarkov.exe"
                    | "baldursgate3.exe"
                    | "bg3_dx11.exe"
                    | "cyberpunk2077.exe"
                    | "gta5.exe"
            )
        {
            return Some(ChannelId::Game);
        }
    }

    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_classify_smart_auto_route_games_media_chat_and_exclusions() {
        let cfg = AutoRouteConfig::default();

        // Steam / Epic / Unreal Shipping games -> GAME
        assert_eq!(
            classify_smart_auto_route(
                "CoreKeeper.exe",
                r"D:\SteamLibrary\steamapps\common\Core Keeper\CoreKeeper.exe",
                &cfg
            ),
            Some(ChannelId::Game)
        );
        assert_eq!(
            classify_smart_auto_route(
                "MyGame-Win64-Shipping.exe",
                r"C:\Games\MyGame\Binaries\Win64\MyGame-Win64-Shipping.exe",
                &cfg
            ),
            Some(ChannelId::Game)
        );
        // Steam utility (Wallpaper Engine) must NOT auto-route to GAME
        assert_eq!(
            classify_smart_auto_route(
                "wallpaper64.exe",
                r"C:\Program Files (x86)\Steam\steamapps\common\wallpaper_engine\wallpaper64.exe",
                &cfg
            ),
            None
        );

        // Browsers & Music -> MEDIA
        assert_eq!(
            classify_smart_auto_route(
                "firefox.exe",
                r"C:\Program Files\Mozilla Firefox\firefox.exe",
                &cfg
            ),
            Some(ChannelId::Media)
        );
        assert_eq!(
            classify_smart_auto_route("Spotify.exe", "", &cfg),
            Some(ChannelId::Media)
        );

        // Voice apps -> CHAT
        assert_eq!(
            classify_smart_auto_route("Zoom.exe", "", &cfg),
            Some(ChannelId::Chat)
        );
        assert_eq!(
            classify_smart_auto_route("ts3client_win64.exe", "", &cfg),
            Some(ChannelId::Chat)
        );

        // Respect individual category toggles & master disable
        let no_games = AutoRouteConfig {
            auto_games: false,
            ..cfg
        };
        assert_eq!(
            classify_smart_auto_route(
                "CoreKeeper.exe",
                r"D:\SteamLibrary\steamapps\common\Core Keeper\CoreKeeper.exe",
                &no_games
            ),
            None
        );
        let disabled = AutoRouteConfig {
            enabled: false,
            ..cfg
        };
        assert_eq!(
            classify_smart_auto_route("Spotify.exe", "", &disabled),
            None
        );
    }

    #[test]
    fn test_windows_meter_sampler_filters_loopback_mirrors() {
        let mut routes = HashMap::new();
        routes.insert("discord (voice)".to_string(), ChannelId::Chat);
        routes.insert("discord (media)".to_string(), ChannelId::Media);
        routes.insert("firefox.exe".to_string(), ChannelId::Media);
        routes.insert("system sounds".to_string(), ChannelId::Aux);
        let mut sampler = WindowsMeterSampler::new();
        let snap = sampler.sample(&routes, None);
        println!(
            "Live WindowsMeterSampler -> MASTER=({:.5},{:.5}) CHAT=({:.5},{:.5}) MEDIA=({:.5},{:.5}) AUX=({:.5},{:.5})",
            snap.master_l,
            snap.master_r,
            snap.channels_l[ChannelId::Chat.index()],
            snap.channels_r[ChannelId::Chat.index()],
            snap.channels_l[ChannelId::Media.index()],
            snap.channels_r[ChannelId::Media.index()],
            snap.channels_l[ChannelId::Aux.index()],
            snap.channels_r[ChannelId::Aux.index()],
        );
    }

    #[test]
    fn test_nt_query_command_line_self_and_discord_split() {
        let self_cmd = imp::process_command_line_from_pid(std::process::id())
            .expect("NtQueryInformationProcess should read own command line");
        assert!(!self_cmd.is_empty());

        let mut routes = HashMap::new();
        routes.insert("discord (voice)".to_string(), ChannelId::Chat);
        routes.insert("discord (media)".to_string(), ChannelId::Media);
        let sessions = enumerate_and_sync(&routes, None);
        for s in sessions
            .iter()
            .filter(|s| s.process_name.to_ascii_lowercase().contains("discord"))
        {
            println!(
                "Detected Discord session: proc='{}' disp='{}' kind={:?} pids={:?} ch={:?}",
                s.process_name, s.display_name, s.kind, s.all_pids, s.assigned_channel
            );
        }
    }

    #[test]
    fn test_parse_process_info_from_session_identifier() {
        let sid = "{0.0.0.00000000}.{6517d0b5-cee6-4e15-9b43-d00c82dda568}|\\Device\\HarddiskVolume8\\SteamLibrary\\steamapps\\common\\SilverPalace\\SilverPalace_1.2.8_2345_011eshsb7k.exe%b{00000000-0000-0000-0000-000000000000}";
        let (name, path) = imp::parse_process_info_from_session_id(sid)
            .expect("should extract exe name and NT image path from WASAPI session id");
        assert_eq!(name, "SilverPalace_1.2.8_2345_011eshsb7k.exe");
        assert!(path.contains("steamapps\\common\\SilverPalace"));

        // Smart Auto-Route should also recognize elevated Steam games via the extracted path
        assert_eq!(
            classify_smart_auto_route(&name, &path, &AutoRouteConfig::default()),
            Some(ChannelId::Game)
        );

        // System sounds / cross-process markers must return None
        let sys_sid = "{0.0.0.00000000}.{22e005b1-3d8d-4c7b-b056-e9ad6ef6891e}|#%b{A9EF3FD9-4240-455E-A4D5-F2B3301887B2}";
        assert_eq!(imp::parse_process_info_from_session_id(sys_sid), None);
    }
}
