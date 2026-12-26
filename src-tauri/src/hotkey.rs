//! Zero-CPU Windows system-wide global hotkey listener (`RegisterHotKey` + `GetMessageW`).
//!
//! Supports up to 6 simultaneous in-game/global shortcuts without polling:
//! - `Overlay` (Game Bar HUD toggle)
//! - `MicMute` (Hardware mic mute toggle)
//! - `MasterMute` (Personal Master + Windows system mute toggle)
//! - `ChatMixGame` (Nudge ChatMix toward Game)
//! - `ChatMixChat` (Nudge ChatMix toward Chat)
//! - `OutputSwitch` (1-click Quick Output A ↔ B toggle)

use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};

use serde::{Deserialize, Serialize};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyAction {
    Overlay,
    MicMute,
    MasterMute,
    ChatMixGame,
    ChatMixChat,
    OutputSwitch,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 6] = [
        HotkeyAction::Overlay,
        HotkeyAction::MicMute,
        HotkeyAction::MasterMute,
        HotkeyAction::ChatMixGame,
        HotkeyAction::ChatMixChat,
        HotkeyAction::OutputSwitch,
    ];

    pub const fn win32_id(self) -> i32 {
        match self {
            HotkeyAction::Overlay => 0x414D,
            HotkeyAction::MicMute => 0x414E,
            HotkeyAction::MasterMute => 0x414F,
            HotkeyAction::ChatMixGame => 0x4150,
            HotkeyAction::ChatMixChat => 0x4151,
            HotkeyAction::OutputSwitch => 0x4152,
        }
    }

    pub fn from_win32_id(id: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.win32_id() as usize == id)
    }

    pub const fn label(self) -> &'static str {
        match self {
            HotkeyAction::Overlay => "Game Bar HUD",
            HotkeyAction::MicMute => "Mic Mute",
            HotkeyAction::MasterMute => "Master Mute",
            HotkeyAction::ChatMixGame => "ChatMix → Game",
            HotkeyAction::ChatMixChat => "ChatMix → Chat",
            HotkeyAction::OutputSwitch => "Output A ↔ B",
        }
    }
}

#[cfg(windows)]
const WM_UPDATE_HOTKEY: u32 = WM_USER + 42;

struct UpdateRequest {
    action: HotkeyAction,
    spec: String,
    reply: mpsc::Sender<Result<(), String>>,
}

/// Handle to the running global hotkey thread, supporting live multi-action shortcut updates.
pub struct GlobalHotkeyManager {
    #[cfg(windows)]
    thread_id: u32,
    pending: Arc<Mutex<Vec<UpdateRequest>>>,
}

impl GlobalHotkeyManager {
    pub fn spawn<F>(initial_bindings: HashMap<HotkeyAction, String>, on_trigger: F) -> Self
    where
        F: Fn(HotkeyAction) + Send + 'static,
    {
        let pending: Arc<Mutex<Vec<UpdateRequest>>> = Arc::new(Mutex::new(Vec::new()));

        #[cfg(windows)]
        {
            let (tid_tx, tid_rx) = mpsc::channel::<u32>();
            let pending_bg = Arc::clone(&pending);

            std::thread::Builder::new()
                .name("audiomix-global-hotkey".to_string())
                .spawn(move || unsafe {
                    // Force creation of this thread's Win32 message queue before sharing thread ID
                    let mut msg = MSG::default();
                    let _ = PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_NOREMOVE);
                    let tid = GetCurrentThreadId();
                    let _ = tid_tx.send(tid);

                    let mut active: HashMap<HotkeyAction, (HOT_KEY_MODIFIERS, u32)> =
                        HashMap::new();

                    for action in HotkeyAction::ALL {
                        if let Some(spec) = initial_bindings.get(&action) {
                            if let Ok(Some((mods, vk))) = parse_hotkey_spec(spec) {
                                if !active.values().any(|&v| v == (mods, vk))
                                    && RegisterHotKey(
                                        HWND::default(),
                                        action.win32_id(),
                                        mods | MOD_NOREPEAT,
                                        vk,
                                    )
                                    .is_ok()
                                {
                                    active.insert(action, (mods, vk));
                                }
                            }
                        }
                    }

                    while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                        if msg.message == WM_HOTKEY {
                            if let Some(action) = HotkeyAction::from_win32_id(msg.wParam.0) {
                                on_trigger(action);
                            }
                        } else if msg.message == WM_UPDATE_HOTKEY {
                            let reqs: Vec<UpdateRequest> = pending_bg
                                .lock()
                                .map(|mut g| g.drain(..).collect())
                                .unwrap_or_default();

                            for req in reqs {
                                let res = match parse_hotkey_spec(&req.spec) {
                                    Err(e) => Err(e),
                                    Ok(None) => {
                                        if active.remove(&req.action).is_some() {
                                            let _ = UnregisterHotKey(
                                                HWND::default(),
                                                req.action.win32_id(),
                                            );
                                        }
                                        Ok(())
                                    }
                                    Ok(Some((mods, vk))) => {
                                        if active.get(&req.action) == Some(&(mods, vk)) {
                                            Ok(())
                                        } else if let Some((conflict_action, _)) = active
                                            .iter()
                                            .find(|(&a, &combo)| a != req.action && combo == (mods, vk))
                                        {
                                            Err(format!(
                                                "Shortcut '{}' is already assigned to '{}' in AudioMix.",
                                                req.spec,
                                                conflict_action.label()
                                            ))
                                        } else {
                                            let prev = active.remove(&req.action);
                                            if prev.is_some() {
                                                let _ = UnregisterHotKey(
                                                    HWND::default(),
                                                    req.action.win32_id(),
                                                );
                                            }
                                            if RegisterHotKey(
                                                HWND::default(),
                                                req.action.win32_id(),
                                                mods | MOD_NOREPEAT,
                                                vk,
                                            )
                                            .is_ok()
                                            {
                                                active.insert(req.action, (mods, vk));
                                                Ok(())
                                            } else {
                                                // Roll back previous working binding so a failed update never drops the user's shortcut
                                                if let Some((pm, pvk)) = prev {
                                                    if RegisterHotKey(
                                                        HWND::default(),
                                                        req.action.win32_id(),
                                                        pm | MOD_NOREPEAT,
                                                        pvk,
                                                    )
                                                    .is_ok()
                                                    {
                                                        active.insert(req.action, (pm, pvk));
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

                    for action in active.keys() {
                        let _ = UnregisterHotKey(HWND::default(), action.win32_id());
                    }
                })
                .expect("failed to spawn global hotkey thread");

            let thread_id = tid_rx.recv().unwrap_or(0);
            Self { thread_id, pending }
        }

        #[cfg(not(windows))]
        {
            let _ = (initial_bindings, on_trigger);
            Self { pending }
        }
    }

    /// Update a specific action's active global shortcut live without restarting AudioMix.
    pub fn update_action(&self, action: HotkeyAction, spec: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            if self.thread_id == 0 {
                return Err("Global hotkey thread unavailable".to_string());
            }
            let (tx, rx) = mpsc::channel();
            {
                let mut guard = self.pending.lock().unwrap();
                guard.push(UpdateRequest {
                    action,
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
            let _ = (action, spec);
            Ok(())
        }
    }
}

/// Parse a human-readable hotkey string such as `"Ctrl+Alt+M"`, `"Ctrl+Alt+Left"`, `"F9"`,
/// `"Pause"`, or `"None"` / `""` (disables that global shortcut).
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
            "backspace" | "bksp" => vk = Some(0x08),
            "pause" | "break" => vk = Some(0x13),
            "scrolllock" | "scroll" => vk = Some(0x91),
            "insert" | "ins" => vk = Some(0x2D),
            "delete" | "del" => vk = Some(0x2E),
            "home" => vk = Some(0x24),
            "end" => vk = Some(0x23),
            "pageup" | "pgup" => vk = Some(0x21),
            "pagedown" | "pgdn" => vk = Some(0x22),
            "left" | "arrowleft" => vk = Some(0x25),
            "up" | "arrowup" => vk = Some(0x26),
            "right" | "arrowright" => vk = Some(0x27),
            "down" | "arrowdown" => vk = Some(0x28),
            "tilde" | "backquote" | "`" => vk = Some(0xC0),
            "-" | "minus" => vk = Some(0xBD),
            "=" | "equal" | "plus" => vk = Some(0xBB),
            "[" | "bracketleft" => vk = Some(0xDB),
            "]" | "bracketright" => vk = Some(0xDD),
            "\\" | "backslash" => vk = Some(0xDC),
            ";" | "semicolon" => vk = Some(0xBA),
            "'" | "quote" => vk = Some(0xDE),
            "," | "comma" => vk = Some(0xBC),
            "." | "period" => vk = Some(0xBE),
            "/" | "slash" => vk = Some(0xBF),
            "num*" | "numpadmultiply" => vk = Some(0x6A),
            "num+" | "numpadadd" => vk = Some(0x6B),
            "num-" | "numpadsubtract" => vk = Some(0x6D),
            "num." | "numpaddecimal" => vk = Some(0x6E),
            "num/" | "numpaddivide" => vk = Some(0x6F),
            s if (s.starts_with("num") || s.starts_with("numpad"))
                && s.trim_start_matches("numpad").trim_start_matches("num").len() == 1 =>
            {
                let digit = s.trim_start_matches("numpad").trim_start_matches("num");
                if let Ok(n) = digit.parse::<u32>() {
                    if n <= 9 {
                        vk = Some(0x60 + n);
                    } else {
                        return Err(format!("Unsupported numpad key: '{part}'"));
                    }
                } else {
                    return Err(format!("Unsupported numpad key: '{part}'"));
                }
            }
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
                    if (1..=24).contains(&n) {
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

    let key = vk.ok_or_else(|| format!("Shortcut '{spec}' is missing a main key (e.g. M or Left)."))?;
    let is_standalone_ok = (0x70..=0x87).contains(&key) // F1..F24
        || (0x60..=0x6F).contains(&key) // Numpad keys
        || matches!(key, 0x13 | 0x91 | 0x21 | 0x22 | 0x23 | 0x24 | 0x2D); // Pause, ScrollLock, PgUp/Dn, Home/End, Ins
    if mods.0 == 0 && !is_standalone_ok {
        return Err("Shortcut must include a modifier key (Ctrl, Alt, Shift, or Win).".to_string());
    }
    Ok(Some((mods, key)))
}
