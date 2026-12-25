//! Zero-CPU Windows system-wide global hotkey listener (`RegisterHotKey` + `GetMessageW`).
//!
//! Allows popping open and dismissing AudioMix's compact Quick-Mixer Overlay from any app
//! or borderless game even while AudioMix is minimized to the system tray.

use std::sync::{mpsc, Arc, Mutex};

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentThreadId;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_USER,
};

const HOTKEY_ID: i32 = 0x414D; // "AM"
const WM_UPDATE_HOTKEY: u32 = WM_USER + 42;

struct UpdateRequest {
    spec: String,
    reply: mpsc::Sender<Result<(), String>>,
}

/// Handle to the running global hotkey thread, supporting live shortcut updates.
pub struct GlobalHotkeyManager {
    #[cfg(windows)]
    thread_id: u32,
    pending: Arc<Mutex<Option<UpdateRequest>>>,
}

impl GlobalHotkeyManager {
    pub fn spawn<F>(initial_spec: &str, on_trigger: F) -> Self
    where
        F: Fn() + Send + 'static,
    {
        let pending: Arc<Mutex<Option<UpdateRequest>>> = Arc::new(Mutex::new(None));

        #[cfg(windows)]
        {
            let (tid_tx, tid_rx) = mpsc::channel::<u32>();
            let init = initial_spec.to_string();
            let pending_bg = Arc::clone(&pending);

            std::thread::Builder::new()
                .name("audiomix-global-hotkey".to_string())
                .spawn(move || unsafe {
                    // Force creation of this thread's Win32 message queue before sharing thread ID
                    let mut msg = MSG::default();
                    let _ = PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_NOREMOVE);
                    let tid = GetCurrentThreadId();
                    let _ = tid_tx.send(tid);

                    let mut current_binding: Option<(HOT_KEY_MODIFIERS, u32)> = None;
                    if let Ok(Some((mods, vk))) = parse_hotkey_spec(&init) {
                        if RegisterHotKey(HWND::default(), HOTKEY_ID, mods | MOD_NOREPEAT, vk)
                            .is_ok()
                        {
                            current_binding = Some((mods, vk));
                        }
                    }

                    while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                        if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
                            on_trigger();
                        } else if msg.message == WM_UPDATE_HOTKEY {
                            let req = pending_bg.lock().ok().and_then(|mut g| g.take());
                            if let Some(req) = req {
                                let res = match parse_hotkey_spec(&req.spec) {
                                    Err(e) => Err(e),
                                    Ok(None) => {
                                        if current_binding.is_some() {
                                            let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID);
                                            current_binding = None;
                                        }
                                        Ok(())
                                    }
                                    Ok(Some((mods, vk))) => {
                                        if current_binding == Some((mods, vk)) {
                                            Ok(())
                                        } else {
                                            let prev = current_binding;
                                            if prev.is_some() {
                                                let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID);
                                                current_binding = None;
                                            }
                                            if RegisterHotKey(
                                                HWND::default(),
                                                HOTKEY_ID,
                                                mods | MOD_NOREPEAT,
                                                vk,
                                            )
                                            .is_ok()
                                            {
                                                current_binding = Some((mods, vk));
                                                Ok(())
                                            } else {
                                                // Restore previous working binding so a failed update never leaves the user hotkey-less
                                                if let Some((pm, pvk)) = prev {
                                                    if RegisterHotKey(
                                                        HWND::default(),
                                                        HOTKEY_ID,
                                                        pm | MOD_NOREPEAT,
                                                        pvk,
                                                    )
                                                    .is_ok()
                                                    {
                                                        current_binding = Some((pm, pvk));
                                                    }
                                                }
                                                Err(format!(
                                                    "Shortcut '{}' is already reserved by Windows or another application. Try another combination.",
                                                    req.spec
                                                ))
                                            }
                                        }
                                    }
                                };
                                let _ = req.reply.send(res);
                            }
                        }
                    }

                    if current_binding.is_some() {
                        let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID);
                    }
                })
                .expect("failed to spawn global hotkey thread");

            let thread_id = tid_rx.recv().unwrap_or(0);
            Self { thread_id, pending }
        }

        #[cfg(not(windows))]
        {
            let _ = (initial_spec, on_trigger);
            Self { pending }
        }
    }

    /// Update the active global shortcut live without restarting AudioMix.
    pub fn update(&self, spec: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            if self.thread_id == 0 {
                return Err("Global hotkey thread unavailable".to_string());
            }
            let (tx, rx) = mpsc::channel();
            {
                let mut guard = self.pending.lock().unwrap();
                *guard = Some(UpdateRequest {
                    spec: spec.to_string(),
                    reply: tx,
                });
            }
            unsafe {
                PostThreadMessageW(
                    self.thread_id,
                    WM_UPDATE_HOTKEY,
                    WPARAM(0),
                    LPARAM(0),
                )
                .map_err(|_| "Failed to notify global hotkey thread".to_string())?;
            }
            rx.recv()
                .map_err(|_| "Global hotkey update canceled".to_string())?
        }
        #[cfg(not(windows))]
        {
            let _ = spec;
            Ok(())
        }
    }
}

/// Parse a human-readable hotkey string such as `"Ctrl+Alt+M"`, `"Win+Alt+A"`, `"Alt+Shift+M"`,
/// or `"None"` / `""` (disables global shortcut).
#[cfg(windows)]
pub fn parse_hotkey_spec(spec: &str) -> Result<Option<(HOT_KEY_MODIFIERS, u32)>, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("off")
        || trimmed.eq_ignore_ascii_case("disabled")
    {
        return Ok(None);
    }

    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut vk: Option<u32> = None;

    for part in trimmed.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "super" | "meta" => mods |= MOD_WIN,
            "space" => vk = Some(0x20),
            "tab" => vk = Some(0x09),
            "tilde" | "backquote" | "`" => vk = Some(0xC0),
            s if s.len() == 1 => {
                let b = s.as_bytes()[0].to_ascii_uppercase();
                if b.is_ascii_uppercase() || b.is_ascii_digit() {
                    vk = Some(b as u32);
                } else {
                    return Err(format!("Unsupported shortcut key: '{part}'"));
                }
            }
            s if s.starts_with('f') && s.len() <= 3 => {
                if let Ok(n) = s[1..].parse::<u32>() {
                    if (1..=12).contains(&n) {
                        vk = Some(0x70 + (n - 1));
                    } else {
                        return Err(format!("Unsupported function key: '{part}'"));
                    }
                } else {
                    return Err(format!("Unsupported shortcut key: '{part}'"));
                }
            }
            _ => return Err(format!("Unsupported shortcut token: '{part}'")),
        }
    }

    let key = vk.ok_or_else(|| format!("Shortcut '{spec}' is missing a main key (e.g. M or A)."))?;
    if mods.0 == 0 && !(0x70..=0x7B).contains(&key) {
        return Err("Shortcut must include a modifier key (Ctrl, Alt, Shift, or Win).".to_string());
    }
    Ok(Some((mods, key)))
}
