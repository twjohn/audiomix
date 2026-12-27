//! Native AudioMix Virtual Speakers via pure-Rust USB/IP v0x0111 + USB Audio Class 1.0 (UAC1).
//!
//! Exports 4 playback-only virtual USB audio speakers directly into Windows via Microsoft's
//! built-in `usbaudio.sys` (transported by the official EV-signed `usbip-win2` bus driver):
//! - Bus `1-1`: `AudioMix - Game`
//! - Bus `1-2`: `AudioMix - Chat`
//! - Bus `1-3`: `AudioMix - Media`
//! - Bus `1-4`: `AudioMix - Aux`
//!
//! Because each device is strictly **playback-only** (Isochronous OUT endpoint 1, zero capture
//! endpoints), Windows never creates fake microphones or hijacks your physical microphone, and
//! incoming 48 kHz stereo PCM feeds directly into `AdaptiveInputProducer` -> `MixerGraph`'s
//! zero-allocation RT DSP chain with ~8-15 ms latency (no external virtual cable app required).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::resample::AdaptiveInputProducer;

pub const USBIP_VERSION: u16 = 0x0111;
pub const USBIP_DEFAULT_PORT: u16 = 3240;
pub const USBIP_RELEASES_URL: &str = "https://github.com/vadimgrn/usbip-win2/releases/latest";

const OP_REQ_DEVLIST: u16 = 0x8005;
const OP_REP_DEVLIST: u16 = 0x0005;
const OP_REQ_IMPORT: u16 = 0x8003;
const OP_REP_IMPORT: u16 = 0x0003;

const USBIP_CMD_SUBMIT: u32 = 0x0000_0001;
const USBIP_CMD_UNLINK: u32 = 0x0000_0002;
const USBIP_RET_SUBMIT: u32 = 0x0000_0003;
const USBIP_RET_UNLINK: u32 = 0x0000_0004;

const USB_SPEED_FULL: u32 = 2;
const VID_AUDIOMIX: u16 = 0x1209;
const PID_AUDIOMIX_BASE: u16 = 0xA010;

pub const NATIVE_SPEAKER_DEFS: [(&str, &str, &str, u16); 4] = [
    ("1-1", "AudioMix - Game", "AMIX-GAME-01", PID_AUDIOMIX_BASE),
    ("1-2", "AudioMix - Chat", "AMIX-CHAT-02", PID_AUDIOMIX_BASE + 1),
    ("1-3", "AudioMix - Media", "AMIX-MEDIA-03", PID_AUDIOMIX_BASE + 2),
    ("1-4", "AudioMix - Aux", "AMIX-AUX-04", PID_AUDIOMIX_BASE + 3),
];

/// Expected Windows render endpoint display name substring for each native AudioMix speaker.
pub fn native_speaker_product_name(ch_idx: usize) -> Option<&'static str> {
    NATIVE_SPEAKER_DEFS.get(ch_idx).map(|d| d.1)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeVirtualStatus {
    pub usbip_installed: bool,
    pub usbip_path: Option<String>,
    pub is_elevated: bool,
    pub downloaded_installer_path: Option<String>,
    pub audiomix_exe_path: Option<String>,
    pub releases_url: String,
    pub server_running: bool,
    pub server_port: u16,
    pub attached_mask: [bool; 4],
    pub last_error: Option<String>,
}

/// Check whether the current AudioMix process is running with Windows Administrator privileges
/// (required by `usbip.exe attach` to mount virtual USB audio speakers).
#[cfg(windows)]
pub fn is_process_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elev as *mut TOKEN_ELEVATION).cast()),
            core::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elev.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
pub fn is_process_elevated() -> bool {
    false
}

/// Scan the user's Downloads folder for an already-downloaded `usbip-win2` installer (`USBip-*.exe`).
pub fn find_downloaded_usbip_installer() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    let downloads = PathBuf::from(profile).join("Downloads");
    let entries = std::fs::read_dir(downloads).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("usbip") && (lower.ends_with(".exe") || lower.ends_with(".msi")) {
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                best = Some((mtime, path));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Open the official EV-signed `usbip-win2` GitHub Releases page in the user's default browser.
pub fn open_usbip_download_page() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", USBIP_RELEASES_URL])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Only supported on Windows".to_string())
    }
}

/// Launch a downloaded `USBip-*.exe` installer from Downloads via Windows Shell (triggers standard UAC).
pub fn launch_downloaded_usbip_installer() -> Result<String, String> {
    let installer = find_downloaded_usbip_installer().ok_or_else(|| {
        "No downloaded USBip installer found in Downloads. Click Download usbip-win2 to get the official release."
            .to_string()
    })?;
    let path_str = installer.to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &path_str])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to launch installer: {e}"))?;
        Ok(path_str)
    }
    #[cfg(not(windows))]
    {
        Err(format!("Unsupported platform for {path_str}"))
    }
}

/// Locate the official `usbip-win2` CLI executable (`usbip.exe`) if installed.
pub fn find_usbip_exe() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from(r"C:\Program Files\USBip\usbip.exe"),
        PathBuf::from(r"C:\Program Files (x86)\USBip\usbip.exe"),
    ];
    for p in candidates {
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join("usbip.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Shared runtime managing AudioMix's embedded USB/IP UAC1 server and 4 lock-free PCM bridges.
pub struct NativeVirtualAudioHost {
    producers: [Arc<Mutex<Option<AdaptiveInputProducer>>>; 4],
    attached_flags: [Arc<AtomicBool>; 4],
    server_running: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    server_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    port: u16,
    last_error: Arc<Mutex<Option<String>>>,
}

impl NativeVirtualAudioHost {
    pub fn new(port: u16) -> Self {
        Self {
            producers: core::array::from_fn(|_| Arc::new(Mutex::new(None))),
            attached_flags: core::array::from_fn(|_| Arc::new(AtomicBool::new(false))),
            server_running: Arc::new(AtomicBool::new(false)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            server_thread: Mutex::new(None),
            port,
            last_error: Arc::new(Mutex::new(None)),
        }
    }

    pub fn bind_channel_producer(&self, ch_idx: usize, prod: Option<AdaptiveInputProducer>) {
        if let Some(slot) = self.producers.get(ch_idx) {
            if let Ok(mut guard) = slot.lock() {
                *guard = prod;
            }
        }
    }

    pub fn clear_all_producers(&self) {
        for slot in &self.producers {
            if let Ok(mut guard) = slot.lock() {
                *guard = None;
            }
        }
    }

    pub fn status(&self) -> NativeVirtualStatus {
        let exe = find_usbip_exe();
        NativeVirtualStatus {
            usbip_installed: exe.is_some(),
            usbip_path: exe.map(|p| p.to_string_lossy().into_owned()),
            is_elevated: is_process_elevated(),
            downloaded_installer_path: find_downloaded_usbip_installer()
                .map(|p| p.to_string_lossy().into_owned()),
            audiomix_exe_path: std::env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().into_owned()),
            releases_url: USBIP_RELEASES_URL.to_string(),
            server_running: self.server_running.load(Ordering::Relaxed),
            server_port: self.port,
            attached_mask: core::array::from_fn(|i| {
                self.attached_flags[i].load(Ordering::Relaxed)
            }),
            last_error: self.last_error.lock().ok().and_then(|g| g.clone()),
        }
    }

    /// Start the background USB/IP v0x0111 TCP server if not already running.
    pub fn ensure_server_started(&self) -> Result<(), String> {
        let mut thread_slot = self
            .server_thread
            .lock()
            .map_err(|_| "USB/IP server lock poisoned".to_string())?;
        if self.server_running.load(Ordering::Relaxed) && !self.stop_flag.load(Ordering::Relaxed) {
            return Ok(());
        }
        // If a previous server thread is stopping, wait synchronously for it to release port 3240.
        if let Some(prev) = thread_slot.take() {
            self.stop_flag.store(true, Ordering::Relaxed);
            let _ = prev.join();
        }
        let addr = format!("127.0.0.1:{}", self.port);
        let listener = TcpListener::bind(&addr).map_err(|e| {
            let msg = format!(
                "Could not bind AudioMix USB/IP server on {addr}: {e} (close any other USB/IP server such as Virtual Cables if running)"
            );
            if let Ok(mut err) = self.last_error.lock() {
                *err = Some(msg.clone());
            }
            msg
        })?;
        let _ = listener.set_nonblocking(true);

        self.stop_flag.store(false, Ordering::Relaxed);
        self.server_running.store(true, Ordering::Relaxed);
        if let Ok(mut err) = self.last_error.lock() {
            *err = None;
        }

        let producers = self.producers.clone();
        let attached_flags = self.attached_flags.clone();
        let stop_flag = Arc::clone(&self.stop_flag);
        let server_running = Arc::clone(&self.server_running);

        let handle = std::thread::Builder::new()
            .name("audiomix-usbip-server".to_string())
            .spawn(move || {
                while !stop_flag.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nodelay(true);
                            let _ = stream.set_nonblocking(false);
                            let prods = producers.clone();
                            let flags = attached_flags.clone();
                            let stop = Arc::clone(&stop_flag);
                            std::thread::spawn(move || {
                                handle_usbip_client(stream, prods, flags, stop);
                            });
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(25));
                        }
                        Err(_) => {
                            std::thread::sleep(Duration::from_millis(25));
                        }
                    }
                }
                server_running.store(false, Ordering::Relaxed);
            })
            .map_err(|e| format!("Failed to spawn USB/IP server thread: {e}"))?;
        *thread_slot = Some(handle);

        Ok(())
    }

    pub fn stop_server(&self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Ok(mut slot) = self.server_thread.lock() {
            if let Some(handle) = slot.take() {
                let _ = handle.join();
            }
        }
        self.server_running.store(false, Ordering::Relaxed);
    }

    /// Attach all 4 native AudioMix virtual speakers (`1-1`..`1-4`) via `usbip.exe`.
    /// Requires `usbip-win2` installed and elevated privileges (e.g. via Task Scheduler or Run as Admin).
    pub fn attach_all(&self) -> Result<usize, String> {
        self.ensure_server_started()?;
        let exe = find_usbip_exe().ok_or_else(|| {
            "usbip-win2 driver is not installed. Run USBip-0.9.8.1-x64.exe (official signed driver) once and restart if requested."
                .to_string()
        })?;

        let mut attached_now = 0usize;
        let mut last_err: Option<String> = None;

        for (idx, (busid, _, _, _)) in NATIVE_SPEAKER_DEFS.iter().enumerate() {
            if self.attached_flags[idx].load(Ordering::Relaxed) {
                attached_now += 1;
                continue;
            }
            let out = run_hidden_command(&exe, &["attach", "-r", "127.0.0.1", "-b", busid]);
            match out {
                Ok((ok, stdout, stderr)) => {
                    if ok {
                        attached_now += 1;
                    } else {
                        let combined = format!("{} {}", stdout.trim(), stderr.trim())
                            .trim()
                            .to_string();
                        if combined.to_ascii_lowercase().contains("already") {
                            attached_now += 1;
                        } else {
                            last_err = Some(combined);
                        }
                    }
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        if attached_now == 0 {
            let err_msg = last_err.unwrap_or_else(|| {
                "Failed to attach virtual speakers (AudioMix needs Administrator privileges to call usbip.exe attach)."
                    .to_string()
            });
            let friendly = if err_msg.to_ascii_lowercase().contains("access")
                || err_msg.to_ascii_lowercase().contains("open")
                || err_msg.to_ascii_lowercase().contains("vhci")
                || err_msg.to_ascii_lowercase().contains("denied")
            {
                format!(
                    "Could not attach native speakers ({err_msg}). Make sure usbip-win2 is installed and launch AudioMix as Administrator (or use the 1-time Task Scheduler boot setup)."
                )
            } else {
                err_msg
            };
            if let Ok(mut e) = self.last_error.lock() {
                *e = Some(friendly.clone());
            }
            return Err(friendly);
        }

        if let Ok(mut e) = self.last_error.lock() {
            *e = None;
        }
        Ok(attached_now)
    }

    /// Detach all currently attached AudioMix USB/IP virtual ports cleanly (e.g. on disable or quit).
    pub fn detach_all(&self) {
        let Some(exe) = find_usbip_exe() else {
            return;
        };
        if let Ok((true, stdout, _)) = run_hidden_command(&exe, &["port"]) {
            // Parse lines like: "Port 01: <Port in Use> at Full Speed(12Mbps)"
            // followed by product/busid lines mentioning AudioMix or 1209:a01x
            let lines: Vec<&str> = stdout.lines().collect();
            let mut cur_port: Option<String> = None;
            let mut ports_to_detach: Vec<String> = Vec::new();
            for line in lines {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("Port ") {
                    if let Some((num, _)) = rest.split_once(':') {
                        cur_port = Some(num.trim().to_string());
                    }
                } else if let Some(p) = &cur_port {
                    let low = trimmed.to_ascii_lowercase();
                    if low.contains("1209:a01")
                        || low.contains("audiomix")
                        || low.contains("127.0.0.1:3240/1-")
                    {
                        if !ports_to_detach.contains(p) {
                            ports_to_detach.push(p.clone());
                        }
                    }
                }
            }
            for port_num in ports_to_detach {
                let _ = run_hidden_command(&exe, &["detach", "-p", &port_num]);
            }
        }
        for flag in &self.attached_flags {
            flag.store(false, Ordering::Relaxed);
        }
    }
}

fn run_hidden_command(exe: &PathBuf, args: &[&str]) -> Result<(bool, String, String), String> {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Failed to launch {}: {e}", exe.display()))?;
    Ok((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    ))
}

// ---------------------------------------------------------------------------
// USB Audio Class 1.0 (UAC1) Descriptors (Playback-Only, 48 kHz 16-bit Stereo)
// ---------------------------------------------------------------------------

fn build_device_descriptor(ch_idx: usize) -> [u8; 18] {
    let pid = NATIVE_SPEAKER_DEFS[ch_idx].3;
    [
        18,                          // bLength
        0x01,                        // bDescriptorType = DEVICE
        0x10, 0x01,                  // bcdUSB = 1.10
        0x00,                        // bDeviceClass (defined at interface level)
        0x00,                        // bDeviceSubClass
        0x00,                        // bDeviceProtocol
        64,                          // bMaxPacketSize0
        (VID_AUDIOMIX & 0xFF) as u8, // idVendor Lo
        (VID_AUDIOMIX >> 8) as u8,   // idVendor Hi
        (pid & 0xFF) as u8,          // idProduct Lo
        (pid >> 8) as u8,            // idProduct Hi
        0x00, 0x01,                  // bcdDevice = 1.00
        1,                           // iManufacturer
        2,                           // iProduct
        3,                           // iSerialNumber
        1,                           // bNumConfigurations
    ]
}

fn build_config_descriptor() -> Vec<u8> {
    // Class-specific AudioControl body: Header(9) + InputTerminal(12) + FeatureUnit(10) + OutputTerminal(9) = 40
    let ac_total_len: u16 = 9 + 12 + 10 + 9;
    let mut cfg = Vec::with_capacity(120);

    // 1. Standard Configuration Descriptor (9 bytes; wTotalLength patched at end)
    cfg.extend_from_slice(&[
        9,    // bLength
        0x02, // bDescriptorType = CONFIGURATION
        0, 0, // wTotalLength (patched below)
        2,    // bNumInterfaces (0 = AudioControl, 1 = AudioStreaming OUT)
        1,    // bConfigurationValue
        0,    // iConfiguration
        0x80, // bmAttributes (Bus powered)
        50,   // bMaxPower (100 mA)
    ]);

    // 2. Standard Interface 0 Descriptor — AudioControl (9 bytes)
    cfg.extend_from_slice(&[
        9,    // bLength
        0x04, // bDescriptorType = INTERFACE
        0,    // bInterfaceNumber = 0
        0,    // bAlternateSetting = 0
        0,    // bNumEndpoints = 0
        0x01, // bInterfaceClass = AUDIO
        0x01, // bInterfaceSubClass = AUDIOCONTROL
        0x00, // bInterfaceProtocol
        0,    // iInterface
    ]);

    // 3. Class-Specific AC Interface Header Descriptor (9 bytes)
    cfg.extend_from_slice(&[
        9,
        0x24, // CS_INTERFACE
        0x01, // HEADER
        0x00,
        0x01, // bcdADC = 1.00
        (ac_total_len & 0xFF) as u8,
        (ac_total_len >> 8) as u8,
        1, // bInCollection = 1 AudioStreaming interface
        1, // baInterfaceNr(1) = 1
    ]);

    // 4. AC Input Terminal (ID=1: USB Streaming, 2ch L+R) (12 bytes)
    cfg.extend_from_slice(&[
        12,
        0x24, // CS_INTERFACE
        0x02, // INPUT_TERMINAL
        1,    // bTerminalID = 1
        0x01,
        0x01, // wTerminalType = USB Streaming (0x0101)
        0,    // bAssocTerminal
        2,    // bNrChannels = 2 (Stereo)
        0x03,
        0x00, // wChannelConfig = Left Front | Right Front
        0,    // iChannelNames
        0,    // iTerminal
    ]);

    // 5. AC Feature Unit (ID=2: Source=1, Master Mute+Volume) (10 bytes)
    cfg.extend_from_slice(&[
        10,
        0x24, // CS_INTERFACE
        0x06, // FEATURE_UNIT
        2,    // bUnitID = 2
        1,    // bSourceID = 1
        1,    // bControlSize = 1 byte per channel
        0x03, // bmaControls(0) Master: D0=Mute, D1=Volume
        0x00, // bmaControls(1) Left
        0x00, // bmaControls(2) Right
        0,    // iFeature
    ]);

    // 6. AC Output Terminal (ID=3: Speaker 0x0301, Source=2) (9 bytes)
    cfg.extend_from_slice(&[
        9,
        0x24, // CS_INTERFACE
        0x03, // OUTPUT_TERMINAL
        3,    // bTerminalID = 3
        0x01,
        0x03, // wTerminalType = Speaker (0x0301)
        0,    // bAssocTerminal
        2,    // bSourceID = 2 (Feature Unit)
        0,    // iTerminal
    ]);

    // 7. Standard Interface 1, Alt 0 — AudioStreaming Zero-Bandwidth Idle (9 bytes)
    cfg.extend_from_slice(&[
        9, 0x04, // INTERFACE
        1,    // bInterfaceNumber = 1
        0,    // bAlternateSetting = 0 (idle)
        0,    // bNumEndpoints = 0
        0x01, // AUDIO
        0x02, // AUDIOSTREAMING
        0x00, 0,
    ]);

    // 8. Standard Interface 1, Alt 1 — AudioStreaming Active Playback (9 bytes)
    cfg.extend_from_slice(&[
        9, 0x04, // INTERFACE
        1,    // bInterfaceNumber = 1
        1,    // bAlternateSetting = 1 (active)
        1,    // bNumEndpoints = 1
        0x01, // AUDIO
        0x02, // AUDIOSTREAMING
        0x00, 0,
    ]);

    // 9. Class-Specific AS General Descriptor (7 bytes)
    cfg.extend_from_slice(&[
        7, 0x24, // CS_INTERFACE
        0x01, // AS_GENERAL
        1,    // bTerminalLink = Input Terminal 1
        1,    // bDelay = 1 ms
        0x01, 0x00, // wFormatTag = PCM (0x0001)
    ]);

    // 10. Class-Specific AS Type I Format Descriptor (48 kHz, 16-bit, 2ch) (11 bytes)
    cfg.extend_from_slice(&[
        11, 0x24, // CS_INTERFACE
        0x02, // FORMAT_TYPE
        0x01, // FORMAT_TYPE_I
        2,    // bNrChannels = 2
        2,    // bSubframeSize = 2 bytes
        16,   // bBitResolution = 16 bits
        1,    // bSamFreqType = 1 discrete frequency
        0x80, 0xBB, 0x00, // 48,000 Hz = 0x00BB80 (little-endian 24-bit)
    ]);

    // 11. Standard Isochronous Audio OUT Endpoint 0x01 (9 bytes per UAC1 spec)
    cfg.extend_from_slice(&[
        9, 0x05, // ENDPOINT
        0x01, // bEndpointAddress = EP 1 OUT
        0x09, // bmAttributes = Isochronous | Adaptive
        0xC8, 0x00, // wMaxPacketSize = 200 bytes (48kHz*2ch*2B = 192 B/ms + headroom)
        1,    // bInterval = 1 ms
        0,    // bRefresh
        0,    // bSynchAddress
    ]);

    // 12. Class-Specific Isochronous Audio Data Endpoint Descriptor (7 bytes)
    cfg.extend_from_slice(&[
        7, 0x25, // CS_ENDPOINT
        0x01, // EP_GENERAL
        0x00, // bmAttributes
        0x00, // bLockDelayUnits
        0x00, 0x00, // wLockDelay
    ]);

    let total = cfg.len() as u16;
    cfg[2] = (total & 0xFF) as u8;
    cfg[3] = (total >> 8) as u8;
    cfg
}

fn build_string_descriptor(text: &str) -> Vec<u8> {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let len = (2 + utf16.len() * 2).min(254);
    let mut out = Vec::with_capacity(len);
    out.push(len as u8);
    out.push(0x03); // STRING
    for ch in utf16.into_iter().take((len - 2) / 2) {
        out.extend_from_slice(&ch.to_le_bytes());
    }
    out
}

fn write_usbip_device_entry(buf: &mut Vec<u8>, ch_idx: usize, include_interfaces: bool) {
    let (busid, _, _, pid) = NATIVE_SPEAKER_DEFS[ch_idx];
    let path_str = format!("/sys/devices/platform/audiomix/{busid}");

    let mut path = [0u8; 256];
    let pb = path_str.as_bytes();
    path[..pb.len().min(255)].copy_from_slice(&pb[..pb.len().min(255)]);
    buf.extend_from_slice(&path);

    let mut bid = [0u8; 32];
    let bb = busid.as_bytes();
    bid[..bb.len().min(31)].copy_from_slice(&bb[..bb.len().min(31)]);
    buf.extend_from_slice(&bid);

    buf.extend_from_slice(&1u32.to_be_bytes()); // busnum = 1
    buf.extend_from_slice(&((ch_idx + 1) as u32).to_be_bytes()); // devnum = 1..4
    buf.extend_from_slice(&USB_SPEED_FULL.to_be_bytes()); // speed = Full (12 Mbps)
    buf.extend_from_slice(&VID_AUDIOMIX.to_be_bytes()); // idVendor
    buf.extend_from_slice(&pid.to_be_bytes()); // idProduct
    buf.extend_from_slice(&0x0100u16.to_be_bytes()); // bcdDevice
    buf.push(0x00); // bDeviceClass
    buf.push(0x00); // bDeviceSubClass
    buf.push(0x00); // bDeviceProtocol
    buf.push(0x01); // bConfigurationValue
    buf.push(0x01); // bNumConfigurations
    buf.push(0x02); // bNumInterfaces (AC + AS Playback)

    if include_interfaces {
        buf.extend_from_slice(&[0x01, 0x01, 0x00, 0x00]); // Interface 0: AudioControl
        buf.extend_from_slice(&[0x01, 0x02, 0x00, 0x00]); // Interface 1: AudioStreaming
    }
}

// ---------------------------------------------------------------------------
// USB/IP v0x0111 Connection & Isochronous Audio Streaming Handler
// ---------------------------------------------------------------------------

struct VirtualUacDevice {
    product_name: &'static str,
    serial: &'static str,
    muted: bool,
    /// Q8.8 dB volume (0x0000 = 0 dB, 0xC400 = -60 dB)
    volume_q8: i16,
    alt_setting: u8,
    config_desc: Vec<u8>,
    device_desc: [u8; 18],
    iso_timeline: Option<Instant>,
    pcm_f32_scratch: Vec<f32>,
}

impl VirtualUacDevice {
    fn new(ch_idx: usize) -> Self {
        let (_, product_name, serial, _) = NATIVE_SPEAKER_DEFS[ch_idx];
        Self {
            product_name,
            serial,
            muted: false,
            volume_q8: 0, // 0.0 dB
            alt_setting: 0,
            config_desc: build_config_descriptor(),
            device_desc: build_device_descriptor(ch_idx),
            iso_timeline: None,
            pcm_f32_scratch: Vec::with_capacity(4096),
        }
    }

    fn handle_control(&mut self, setup: [u8; 8], out_data: &[u8]) -> (i32, Vec<u8>) {
        let bm_req_type = setup[0];
        let b_request = setup[1];
        let w_value = u16::from_le_bytes([setup[2], setup[3]]);
        let w_index = u16::from_le_bytes([setup[4], setup[5]]);
        let w_length = u16::from_le_bytes([setup[6], setup[7]]) as usize;

        let req_type = (bm_req_type >> 5) & 0x03;
        let is_in = (bm_req_type & 0x80) != 0;

        // Standard USB Requests (req_type == 0)
        if req_type == 0 {
            match b_request {
                0x00 => {
                    // GET_STATUS
                    let mut resp = vec![0u8, 0u8];
                    resp.truncate(w_length);
                    return (0, resp);
                }
                0x01 | 0x03 => {
                    // CLEAR_FEATURE / SET_FEATURE
                    return (0, Vec::new());
                }
                0x06 if is_in => {
                    // GET_DESCRIPTOR
                    let desc_type = (w_value >> 8) as u8;
                    let desc_idx = (w_value & 0xFF) as u8;
                    let data = match desc_type {
                        0x01 => self.device_desc.to_vec(),
                        0x02 => self.config_desc.clone(),
                        0x03 => match desc_idx {
                            0 => vec![4, 0x03, 0x09, 0x04], // English (US)
                            1 => build_string_descriptor("AudioMix"),
                            2 => build_string_descriptor(self.product_name),
                            3 => build_string_descriptor(self.serial),
                            _ => return (-32, Vec::new()),
                        },
                        _ => return (-32, Vec::new()),
                    };
                    let take = data.len().min(w_length);
                    return (0, data[..take].to_vec());
                }
                0x08 if is_in => {
                    // GET_CONFIGURATION
                    return (0, vec![1u8][..w_length.min(1)].to_vec());
                }
                0x09 => {
                    // SET_CONFIGURATION
                    return (0, Vec::new());
                }
                0x0A if is_in => {
                    // GET_INTERFACE
                    let alt = if (w_index & 0xFF) == 1 {
                        self.alt_setting
                    } else {
                        0
                    };
                    return (0, vec![alt][..w_length.min(1)].to_vec());
                }
                0x0B => {
                    // SET_INTERFACE
                    if (w_index & 0xFF) == 1 {
                        self.alt_setting = (w_value & 0xFF) as u8;
                        if self.alt_setting == 0 {
                            self.iso_timeline = None;
                        }
                    }
                    return (0, Vec::new());
                }
                _ => return (-32, Vec::new()),
            }
        }

        // UAC1 Class-Specific Requests (req_type == 1)
        if req_type == 1 {
            let cs = (w_value >> 8) as u8;
            let entity_id = (w_index >> 8) as u8;

            // Feature Unit ID = 2 (Mute = 0x01, Volume = 0x02)
            if entity_id == 2 {
                match b_request {
                    0x01 => {
                        // SET_CUR
                        if cs == 0x01 && !out_data.is_empty() {
                            self.muted = out_data[0] != 0;
                        } else if cs == 0x02 && out_data.len() >= 2 {
                            self.volume_q8 = i16::from_le_bytes([out_data[0], out_data[1]]);
                        }
                        return (0, Vec::new());
                    }
                    0x81 if is_in => {
                        // GET_CUR
                        if cs == 0x01 {
                            return (0, vec![u8::from(self.muted)][..w_length.min(1)].to_vec());
                        } else if cs == 0x02 {
                            let b = self.volume_q8.to_le_bytes();
                            return (0, b[..w_length.min(2)].to_vec());
                        }
                    }
                    0x82 if is_in => {
                        // GET_MIN (-60.0 dB = -15360 in Q8.8)
                        let b = (-15360i16).to_le_bytes();
                        return (0, b[..w_length.min(2)].to_vec());
                    }
                    0x83 if is_in => {
                        // GET_MAX (0.0 dB)
                        let b = 0i16.to_le_bytes();
                        return (0, b[..w_length.min(2)].to_vec());
                    }
                    0x84 if is_in => {
                        // GET_RES (0.25 dB = 64 in Q8.8 for smooth Windows volume sync)
                        let b = 64i16.to_le_bytes();
                        return (0, b[..w_length.min(2)].to_vec());
                    }
                    _ => {}
                }
            }

            // Endpoint Sampling Frequency Control (48,000 Hz)
            if (bm_req_type & 0x1F) == 0x02 {
                if b_request == 0x01 {
                    return (0, Vec::new());
                } else if b_request == 0x81 && is_in {
                    let freq = [0x80u8, 0xBB, 0x00];
                    return (0, freq[..w_length.min(3)].to_vec());
                }
            }

            // Default benign ACK for unknown UAC class queries so Windows enumeration never stalls
            if is_in {
                return (0, vec![0u8; w_length.min(64)]);
            } else {
                return (0, Vec::new());
            }
        }

        (-32, Vec::new())
    }

    fn ingest_iso_pcm(
        &mut self,
        payload: &[u8],
        iso_descs: &[(u32, u32)],
        producer_slot: &Arc<Mutex<Option<AdaptiveInputProducer>>>,
    ) {
        self.pcm_f32_scratch.clear();
        let inv = 1.0_f32 / 32768.0_f32;
        // Keep virtual speaker PCM full-scale & unmuted here because Windows' Default Render
        // Endpoint volume & mute (keyboard Vol+/Vol-/Mute) are synced directly to AudioMix's
        // Master Bus across all 4 channels — preventing single-channel mute desync or double attenuation.
        let push_chunk = |bytes: &[u8], out: &mut Vec<f32>| {
            let sample_pairs = bytes.len() / 2;
            for s_idx in 0..sample_pairs {
                let raw = i16::from_le_bytes([bytes[s_idx * 2], bytes[s_idx * 2 + 1]]);
                out.push((raw as f32) * inv);
            }
        };

        if iso_descs.is_empty() {
            push_chunk(payload, &mut self.pcm_f32_scratch);
        } else {
            for &(offset, len) in iso_descs {
                let start = offset as usize;
                let end = start.saturating_add(len as usize).min(payload.len());
                if start < end {
                    push_chunk(&payload[start..end], &mut self.pcm_f32_scratch);
                }
            }
        }

        if !self.pcm_f32_scratch.is_empty() {
            if let Ok(mut guard) = producer_slot.lock() {
                if let Some(prod) = guard.as_mut() {
                    prod.push_interleaved(&self.pcm_f32_scratch, 2);
                }
            }
        }
    }
}

fn handle_usbip_client(
    mut stream: TcpStream,
    producers: [Arc<Mutex<Option<AdaptiveInputProducer>>>; 4],
    attached_flags: [Arc<AtomicBool>; 4],
    stop_flag: Arc<AtomicBool>,
) {
    let mut op_hdr = [0u8; 8];
    if stream.read_exact(&mut op_hdr).is_err() {
        return;
    }
    let version = u16::from_be_bytes([op_hdr[0], op_hdr[1]]);
    let code = u16::from_be_bytes([op_hdr[2], op_hdr[3]]);
    if version != USBIP_VERSION {
        return;
    }

    match code {
        OP_REQ_DEVLIST => {
            let mut reply = Vec::with_capacity(1400);
            reply.extend_from_slice(&USBIP_VERSION.to_be_bytes());
            reply.extend_from_slice(&OP_REP_DEVLIST.to_be_bytes());
            reply.extend_from_slice(&0u32.to_be_bytes()); // status = OK
            reply.extend_from_slice(&(NATIVE_SPEAKER_DEFS.len() as u32).to_be_bytes());
            for ch_idx in 0..NATIVE_SPEAKER_DEFS.len() {
                write_usbip_device_entry(&mut reply, ch_idx, true);
            }
            let _ = stream.write_all(&reply);
            let _ = stream.flush();
        }
        OP_REQ_IMPORT => {
            let mut busid_buf = [0u8; 32];
            if stream.read_exact(&mut busid_buf).is_err() {
                return;
            }
            let end = busid_buf.iter().position(|&b| b == 0).unwrap_or(32);
            let busid = String::from_utf8_lossy(&busid_buf[..end]).into_owned();

            let Some(ch_idx) = NATIVE_SPEAKER_DEFS
                .iter()
                .position(|(id, _, _, _)| *id == busid)
            else {
                let mut err_rep = Vec::with_capacity(8);
                err_rep.extend_from_slice(&USBIP_VERSION.to_be_bytes());
                err_rep.extend_from_slice(&OP_REP_IMPORT.to_be_bytes());
                err_rep.extend_from_slice(&1u32.to_be_bytes()); // status = error
                let _ = stream.write_all(&err_rep);
                return;
            };

            let mut reply = Vec::with_capacity(320);
            reply.extend_from_slice(&USBIP_VERSION.to_be_bytes());
            reply.extend_from_slice(&OP_REP_IMPORT.to_be_bytes());
            reply.extend_from_slice(&0u32.to_be_bytes()); // status = OK
            write_usbip_device_entry(&mut reply, ch_idx, false);
            if stream.write_all(&reply).is_err() || stream.flush().is_err() {
                return;
            }

            attached_flags[ch_idx].store(true, Ordering::Relaxed);
            run_urb_loop(stream, ch_idx, &producers[ch_idx], &stop_flag);
            attached_flags[ch_idx].store(false, Ordering::Relaxed);
        }
        _ => {}
    }
}

/// High-resolution waitable timer (~0.5 ms precision on Windows 10/11 without changing the global
/// system timer tick), eliminating the 15.6 ms `std::thread::sleep` overshoot that starves USB audio.
#[cfg(windows)]
struct HighResPacer {
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl HighResPacer {
    fn new() -> Self {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Threading::{
            CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
        };
        // SYNCHRONIZE (0x00100000) | TIMER_MODIFY_STATE (0x0002)
        const TIMER_ACCESS: u32 = 0x0010_0002;
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ACCESS,
            )
            .unwrap_or(HANDLE::default())
        };
        Self { handle }
    }

    fn sleep_until(&self, target: Instant) {
        use windows::Win32::System::Threading::{SetWaitableTimer, WaitForSingleObject};
        let now = Instant::now();
        let Some(wait) = target.checked_duration_since(now) else {
            return;
        };

        // Pure kernel wait using Windows 10/11 high-resolution waitable timer (~0.5 ms precision,
        // 0.0% CPU spin-wait). Our 30 ms jitter buffer absorbs sub-ms wake variance cleanly.
        if !self.handle.is_invalid() && wait >= Duration::from_micros(300) {
            // Relative time in negative 100-nanosecond intervals
            let due_100ns = -((wait.as_nanos() / 100).max(1) as i64);
            unsafe {
                if SetWaitableTimer(self.handle, &due_100ns, 0, None, None, false).is_ok() {
                    let _ = WaitForSingleObject(self.handle, 50);
                }
            }
        } else if wait >= Duration::from_millis(2) {
            std::thread::sleep(wait - Duration::from_millis(1));
        }
    }
}

#[cfg(windows)]
impl Drop for HighResPacer {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(not(windows))]
struct HighResPacer;

#[cfg(not(windows))]
impl HighResPacer {
    fn new() -> Self {
        Self
    }

    fn sleep_until(&self, target: Instant) {
        if let Some(wait) = target.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }
}

fn run_urb_loop(
    mut stream: TcpStream,
    ch_idx: usize,
    producer_slot: &Arc<Mutex<Option<AdaptiveInputProducer>>>,
    stop_flag: &Arc<AtomicBool>,
) {
    // Register this USB/IP audio receiver thread with Windows MMCSS "Pro Audio" so
    // heavy app/game launches can never preempt incoming virtual speaker audio packets.
    let _mmcss_guard = crate::rt_priority::MmcssAudioGuard::register_pro_audio();
    let mut dev = VirtualUacDevice::new(ch_idx);
    let pacer = HighResPacer::new();
    let mut hdr = [0u8; 48];
    let mut out_buf: Vec<u8> = Vec::with_capacity(8192);
    let mut iso_raw: Vec<u8> = Vec::with_capacity(1024);
    let mut iso_descs: Vec<(u32, u32)> = Vec::with_capacity(64);
    let mut reply_buf: Vec<u8> = Vec::with_capacity(1024);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));

    while !stop_flag.load(Ordering::Relaxed) {
        if read_exact_retry(&mut stream, &mut hdr, &stop_flag).is_err() {
            break;
        }

        let cmd = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
        let seqnum = u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);

        if cmd == USBIP_CMD_UNLINK {
            let mut rep = [0u8; 48];
            rep[0..4].copy_from_slice(&USBIP_RET_UNLINK.to_be_bytes());
            rep[4..8].copy_from_slice(&seqnum.to_be_bytes());
            // status = 0 (already completed synchronously on our timeline)
            if stream.write_all(&rep).is_err() {
                break;
            }
            continue;
        }

        if cmd != USBIP_CMD_SUBMIT {
            break;
        }

        let direction = u32::from_be_bytes([hdr[12], hdr[13], hdr[14], hdr[15]]);
        let ep = u32::from_be_bytes([hdr[16], hdr[17], hdr[18], hdr[19]]);
        let transfer_len = u32::from_be_bytes([hdr[24], hdr[25], hdr[26], hdr[27]]) as usize;
        let start_frame = u32::from_be_bytes([hdr[28], hdr[29], hdr[30], hdr[31]]);
        let num_packets_raw = u32::from_be_bytes([hdr[32], hdr[33], hdr[34], hdr[35]]);
        let setup: [u8; 8] = hdr[40..48].try_into().unwrap();

        // usbip-win2 uses 0xFFFFFFFF for non-isochronous transfers
        let num_iso_packets: usize = if num_packets_raw == 0 || num_packets_raw == 0xFFFF_FFFF {
            0
        } else {
            (num_packets_raw as usize).min(256)
        };

        // Read OUT transfer payload (if direction == 0)
        out_buf.clear();
        if direction == 0 && transfer_len > 0 {
            if transfer_len > 1_048_576 {
                break;
            }
            out_buf.resize(transfer_len, 0);
            if read_exact_retry(&mut stream, &mut out_buf, stop_flag).is_err() {
                break;
            }
        }

        // Read ISO packet descriptors (16 bytes each) if present
        iso_descs.clear();
        if num_iso_packets > 0 {
            let byte_len = num_iso_packets * 16;
            iso_raw.resize(byte_len, 0);
            if read_exact_retry(&mut stream, &mut iso_raw, stop_flag).is_err() {
                break;
            }
            for p in 0..num_iso_packets {
                let base = p * 16;
                let off = u32::from_be_bytes([
                    iso_raw[base],
                    iso_raw[base + 1],
                    iso_raw[base + 2],
                    iso_raw[base + 3],
                ]);
                let len = u32::from_be_bytes([
                    iso_raw[base + 4],
                    iso_raw[base + 5],
                    iso_raw[base + 6],
                    iso_raw[base + 7],
                ]);
                iso_descs.push((off, len));
            }
        }

        reply_buf.clear();
        if ep == 0 {
            // Endpoint 0 Control Transfer
            let (status, in_data) = dev.handle_control(setup, &out_buf);
            let actual_len = if direction == 1 {
                in_data.len() as u32
            } else {
                transfer_len as u32
            };
            write_ret_submit_header(&mut reply_buf, seqnum, status, actual_len, 0, 0);
            if direction == 1 && !in_data.is_empty() {
                reply_buf.extend_from_slice(&in_data);
            }
        } else if ep == 1 && direction == 0 {
            // Endpoint 1 Isochronous Audio Playback OUT -> directly into lock-free RT DSP producer!
            dev.ingest_iso_pcm(&out_buf, &iso_descs, producer_slot);

            // Strictly monotonic 1 ms USB Full-Speed frame timeline:
            // Even if a URB arrives 0.5-5 ms late, advance from `prev + pkt_ms` instead of resetting
            // forward so average sample delivery stays locked to an exact 48,000.00 Hz with zero drift.
            let pkt_ms = (num_iso_packets.max(1) as u64).min(50);
            let now = Instant::now();
            let target = match dev.iso_timeline {
                Some(prev)
                    if prev.saturating_duration_since(now) < Duration::from_millis(80)
                        && now.saturating_duration_since(prev) < Duration::from_millis(80) =>
                {
                    prev + Duration::from_millis(pkt_ms)
                }
                _ => now + Duration::from_millis(pkt_ms),
            };
            dev.iso_timeline = Some(target);
            pacer.sleep_until(target);

            let actual_len = transfer_len as u32;
            write_ret_submit_header(
                &mut reply_buf,
                seqnum,
                0,
                actual_len,
                start_frame,
                num_iso_packets as u32,
            );
            for &(off, len) in &iso_descs {
                reply_buf.extend_from_slice(&off.to_be_bytes());
                reply_buf.extend_from_slice(&len.to_be_bytes());
                reply_buf.extend_from_slice(&len.to_be_bytes()); // actual_length = length
                reply_buf.extend_from_slice(&0u32.to_be_bytes()); // status = 0
            }
        } else {
            // Unexpected endpoint -> stall gracefully
            write_ret_submit_header(&mut reply_buf, seqnum, -32, 0, 0, 0);
        }

        if stream.write_all(&reply_buf).is_err() {
            break;
        }
    }
}

fn read_exact_retry(
    stream: &mut TcpStream,
    buf: &mut [u8],
    stop_flag: &Arc<AtomicBool>,
) -> std::io::Result<()> {
    let mut read_total = 0;
    while read_total < buf.len() {
        if stop_flag.load(Ordering::Relaxed) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "stopped",
            ));
        }
        match stream.read(&mut buf[read_total..]) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "eof",
                ))
            }
            Ok(n) => read_total += n,
            Err(ref e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn write_ret_submit_header(
    out: &mut Vec<u8>,
    seqnum: u32,
    status: i32,
    actual_length: u32,
    start_frame: u32,
    number_of_packets: u32,
) {
    out.extend_from_slice(&USBIP_RET_SUBMIT.to_be_bytes());
    out.extend_from_slice(&seqnum.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // devid = 0 in reply
    out.extend_from_slice(&0u32.to_be_bytes()); // direction = 0 in reply
    out.extend_from_slice(&0u32.to_be_bytes()); // ep = 0 in reply
    out.extend_from_slice(&status.to_be_bytes());
    out.extend_from_slice(&actual_length.to_be_bytes());
    out.extend_from_slice(&start_frame.to_be_bytes());
    out.extend_from_slice(&number_of_packets.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // error_count
    out.extend_from_slice(&[0u8; 8]); // padding
}

/// Helper to check whether a Windows render endpoint name belongs to one of AudioMix's
/// 4 native virtual USB speakers (returns channel index 0..=3).
pub fn native_speaker_channel_index(device_name: &str) -> Option<usize> {
    let low = device_name.to_ascii_lowercase();
    for (i, (_, prod, _, _)) in NATIVE_SPEAKER_DEFS.iter().enumerate() {
        if low.contains(&prod.to_ascii_lowercase()) {
            return Some(i);
        }
    }
    None
}

// Keep AtomicU8 warning-free (reserved for future state telemetry)
#[allow(dead_code)]
fn _unused_marker(_: AtomicU8) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resample::AdaptiveInputConsumer;

    #[test]
    fn test_uac1_descriptors_and_lengths_are_spec_valid() {
        let cfg = build_config_descriptor();
        assert_eq!(cfg[0], 9);
        assert_eq!(cfg[1], 0x02);
        let declared_total = u16::from_le_bytes([cfg[2], cfg[3]]) as usize;
        assert_eq!(declared_total, cfg.len(), "wTotalLength mismatch");
        assert_eq!(cfg[4], 2, "Expected 2 interfaces (AC + AS Playback only)");

        let dev = build_device_descriptor(0);
        assert_eq!(dev[0], 18);
        assert_eq!(dev[1], 0x01);
        assert_eq!(u16::from_le_bytes([dev[8], dev[9]]), VID_AUDIOMIX);
        assert_eq!(u16::from_le_bytes([dev[10], dev[11]]), PID_AUDIOMIX_BASE);
    }

    #[test]
    fn test_usbip_devlist_import_and_iso_pcm_delivery() {
        // Bind ephemeral port for self-contained loopback test
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let host = NativeVirtualAudioHost::new(port);
        let (prod, mut cons) = AdaptiveInputConsumer::pair(48_000, 48_000, 4096);
        host.bind_channel_producer(0, Some(prod));
        host.ensure_server_started().unwrap();

        // 1. Query OP_REQ_DEVLIST
        {
            let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let mut req = Vec::new();
            req.extend_from_slice(&USBIP_VERSION.to_be_bytes());
            req.extend_from_slice(&OP_REQ_DEVLIST.to_be_bytes());
            req.extend_from_slice(&0u32.to_be_bytes());
            c.write_all(&req).unwrap();

            let mut rep_hdr = [0u8; 12];
            c.read_exact(&mut rep_hdr).unwrap();
            assert_eq!(u16::from_be_bytes([rep_hdr[0], rep_hdr[1]]), USBIP_VERSION);
            assert_eq!(u16::from_be_bytes([rep_hdr[2], rep_hdr[3]]), OP_REP_DEVLIST);
            assert_eq!(u32::from_be_bytes([rep_hdr[8], rep_hdr[9], rep_hdr[10], rep_hdr[11]]), 4);
        }

        // 2. Import 1-1 ("AudioMix - Game"), query Device Descriptor, and send 1 ms ISO OUT stereo PCM
        {
            let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let mut imp = Vec::new();
            imp.extend_from_slice(&USBIP_VERSION.to_be_bytes());
            imp.extend_from_slice(&OP_REQ_IMPORT.to_be_bytes());
            imp.extend_from_slice(&0u32.to_be_bytes());
            let mut bid = [0u8; 32];
            bid[..3].copy_from_slice(b"1-1");
            imp.extend_from_slice(&bid);
            c.write_all(&imp).unwrap();

            let mut imp_rep = [0u8; 8 + 312];
            c.read_exact(&mut imp_rep).unwrap();
            assert_eq!(u16::from_be_bytes([imp_rep[2], imp_rep[3]]), OP_REP_IMPORT);
            assert_eq!(u32::from_be_bytes([imp_rep[4], imp_rep[5], imp_rep[6], imp_rep[7]]), 0);

            // Send EP0 GET_DESCRIPTOR (Device, 18 bytes) with 0xFFFFFFFF non-ISO packets
            let mut ctrl = Vec::with_capacity(48);
            ctrl.extend_from_slice(&USBIP_CMD_SUBMIT.to_be_bytes());
            ctrl.extend_from_slice(&1u32.to_be_bytes()); // seq=1
            ctrl.extend_from_slice(&0x0001_0001u32.to_be_bytes());
            ctrl.extend_from_slice(&1u32.to_be_bytes()); // IN
            ctrl.extend_from_slice(&0u32.to_be_bytes()); // EP 0
            ctrl.extend_from_slice(&0u32.to_be_bytes()); // flags
            ctrl.extend_from_slice(&18u32.to_be_bytes()); // len
            ctrl.extend_from_slice(&0u32.to_be_bytes()); // start_frame
            ctrl.extend_from_slice(&0xFFFF_FFFFu32.to_be_bytes()); // non-ISO
            ctrl.extend_from_slice(&0u32.to_be_bytes()); // interval
            ctrl.extend_from_slice(&[0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 18, 0]);
            c.write_all(&ctrl).unwrap();

            let mut ctrl_rep = [0u8; 48 + 18];
            c.read_exact(&mut ctrl_rep).unwrap();
            assert_eq!(u32::from_be_bytes([ctrl_rep[0], ctrl_rep[1], ctrl_rep[2], ctrl_rep[3]]), USBIP_RET_SUBMIT);
            assert_eq!(ctrl_rep[48], 18); // device descriptor length
            assert_eq!(ctrl_rep[49], 0x01);

            // Send 12 ms (12 ISO packets x 48 stereo frames = 576 frames) of +0.5 L / -0.5 R PCM on EP1 OUT
            // (exceeds AdaptiveInputConsumer's 512-frame priming threshold)
            let pkt_count: usize = 12;
            let total_bytes = pkt_count * 192;
            let mut pcm = Vec::with_capacity(total_bytes);
            let l_i16 = 16384i16.to_le_bytes();
            let r_i16 = (-16384i16).to_le_bytes();
            for _ in 0..(pkt_count * 48) {
                pcm.extend_from_slice(&l_i16);
                pcm.extend_from_slice(&r_i16);
            }

            let mut iso = Vec::with_capacity(48 + total_bytes + pkt_count * 16);
            iso.extend_from_slice(&USBIP_CMD_SUBMIT.to_be_bytes());
            iso.extend_from_slice(&2u32.to_be_bytes()); // seq=2
            iso.extend_from_slice(&0x0001_0001u32.to_be_bytes());
            iso.extend_from_slice(&0u32.to_be_bytes()); // OUT
            iso.extend_from_slice(&1u32.to_be_bytes()); // EP 1
            iso.extend_from_slice(&0u32.to_be_bytes());
            iso.extend_from_slice(&(total_bytes as u32).to_be_bytes());
            iso.extend_from_slice(&10u32.to_be_bytes());
            iso.extend_from_slice(&(pkt_count as u32).to_be_bytes());
            iso.extend_from_slice(&1u32.to_be_bytes());
            iso.extend_from_slice(&[0u8; 8]);
            iso.extend_from_slice(&pcm);
            for p in 0..pkt_count {
                iso.extend_from_slice(&((p * 192) as u32).to_be_bytes()); // offset
                iso.extend_from_slice(&192u32.to_be_bytes()); // len
                iso.extend_from_slice(&0u32.to_be_bytes());
                iso.extend_from_slice(&0u32.to_be_bytes());
            }
            c.write_all(&iso).unwrap();

            let mut iso_rep = vec![0u8; 48 + pkt_count * 16];
            c.read_exact(&mut iso_rep).unwrap();
            assert_eq!(u32::from_be_bytes([iso_rep[0], iso_rep[1], iso_rep[2], iso_rep[3]]), USBIP_RET_SUBMIT);
            assert_eq!(u32::from_be_bytes([iso_rep[24], iso_rep[25], iso_rep[26], iso_rep[27]]), total_bytes as u32);
        }

        // Verify audio arrived cleanly in AdaptiveInputConsumer!
        let mut out_l = [0.0_f32; 48];
        let mut out_r = [0.0_f32; 48];
        cons.pull_stereo(&mut out_l, &mut out_r);
        let max_l = out_l.iter().copied().fold(0.0_f32, f32::max);
        let min_r = out_r.iter().copied().fold(0.0_f32, f32::min);
        assert!(max_l > 0.45 && max_l < 0.55, "Expected ~+0.5 L PCM, got {}", max_l);
        assert!(min_r < -0.45 && min_r > -0.55, "Expected ~-0.5 R PCM, got {}", min_r);

        host.stop_server();
    }
}
