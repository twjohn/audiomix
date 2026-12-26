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
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use audio_engine::protocol::{PushToConfig, PushToMode};
use serde::{Deserialize, Serialize};

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentThreadId;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
    MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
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
            "capslock" | "caps" => vk = Some(0x14),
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

/// Parse a Push-to-Mute / Push-to-Talk hold key spec into one or more Win32 virtual key codes.
/// Supports standalone keyboard keys (including `CapsLock`, `RightCtrl`, `RightAlt`, `V`, `Pause`,
/// `F1..F24`, Numpad) as well as mouse buttons (`Mouse3`, `Mouse4`, `Mouse5`) and modifier combos.
pub fn parse_push_to_vks(spec: &str) -> Result<Vec<i32>, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("off")
        || trimmed.eq_ignore_ascii_case("disabled")
    {
        return Ok(Vec::new());
    }

    let mut vks = Vec::new();
    for part in trimmed.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let lower = part.to_ascii_lowercase();
        let vk: i32 = match lower.as_str() {
            "mouse3" | "middlemouse" | "mbutton" => 0x04,
            "mouse4" | "xbutton1" | "mouseback" => 0x05,
            "mouse5" | "xbutton2" | "mouseforward" => 0x06,
            "ctrl" | "control" => 0x11,
            "lctrl" | "leftctrl" | "controlleft" => 0xA2,
            "rctrl" | "rightctrl" | "controlright" => 0xA3,
            "alt" => 0x12,
            "lalt" | "leftalt" | "altleft" => 0xA4,
            "ralt" | "rightalt" | "altright" => 0xA5,
            "shift" => 0x10,
            "lshift" | "leftshift" | "shiftleft" => 0xA0,
            "rshift" | "rightshift" | "shiftright" => 0xA1,
            "win" | "super" | "meta" | "lwin" => 0x5B,
            "rwin" => 0x5C,
            "capslock" | "caps" => 0x14,
            "space" => 0x20,
            "tab" => 0x09,
            "backspace" | "bksp" => 0x08,
            "pause" | "break" => 0x13,
            "scrolllock" | "scroll" => 0x91,
            "insert" | "ins" => 0x2D,
            "delete" | "del" => 0x2E,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" | "pgup" => 0x21,
            "pagedown" | "pgdn" => 0x22,
            "left" | "arrowleft" => 0x25,
            "up" | "arrowup" => 0x26,
            "right" | "arrowright" => 0x27,
            "down" | "arrowdown" => 0x28,
            "tilde" | "backquote" | "`" => 0xC0,
            "-" | "minus" => 0xBD,
            "=" | "equal" | "plus" => 0xBB,
            "[" | "bracketleft" => 0xDB,
            "]" | "bracketright" => 0xDD,
            "\\" | "backslash" => 0xDC,
            ";" | "semicolon" => 0xBA,
            "'" | "quote" => 0xDE,
            "," | "comma" => 0xBC,
            "." | "period" => 0xBE,
            "/" | "slash" => 0xBF,
            "num*" | "numpadmultiply" => 0x6A,
            "num+" | "numpadadd" => 0x6B,
            "num-" | "numpadsubtract" => 0x6D,
            "num." | "numpaddecimal" => 0x6E,
            "num/" | "numpaddivide" => 0x6F,
            s if (s.starts_with("num") || s.starts_with("numpad"))
                && s.trim_start_matches("numpad").trim_start_matches("num").len() == 1 =>
            {
                let digit = s.trim_start_matches("numpad").trim_start_matches("num");
                let n = digit
                    .parse::<i32>()
                    .map_err(|_| format!("Unsupported numpad key: '{part}'"))?;
                if (0..=9).contains(&n) {
                    0x60 + n
                } else {
                    return Err(format!("Unsupported numpad key: '{part}'"));
                }
            }
            s if s.len() == 1 => {
                let b = s.as_bytes()[0].to_ascii_uppercase();
                if b.is_ascii_uppercase() || b.is_ascii_digit() {
                    b as i32
                } else {
                    return Err(format!("Unsupported Push-to key: '{part}'"));
                }
            }
            s if s.starts_with('f') && s.len() <= 3 => {
                let n = s[1..]
                    .parse::<i32>()
                    .map_err(|_| format!("Unsupported function key: '{part}'"))?;
                if (1..=24).contains(&n) {
                    0x70 + (n - 1)
                } else {
                    return Err(format!("Unsupported function key: '{part}'"));
                }
            }
            _ => return Err(format!("Unsupported Push-to key token: '{part}'")),
        };
        if !vks.contains(&vk) {
            vks.push(vk);
        }
    }
    Ok(vks)
}

struct PushToShared {
    mode: PushToMode,
    vks: Vec<i32>,
    release_delay_ms: u32,
}

/// Zero-hook, zero-idle-CPU global Push-to-Mute / Push-to-Talk key & mouse-button monitor.
/// Sleeps on a `Condvar` when disabled (`PushToMode::Off`) and polls `GetAsyncKeyState`
/// at 50 Hz (~0.01% CPU, zero game input hook latency) only while armed.
pub struct PushToManager {
    state: Arc<(Mutex<PushToShared>, Condvar)>,
}

impl PushToManager {
    pub fn spawn<F>(initial: &PushToConfig, on_hold_change: F) -> Self
    where
        F: Fn(PushToMode, bool) + Send + 'static,
    {
        let init_vks = parse_push_to_vks(&initial.key).unwrap_or_default();
        let state = Arc::new((
            Mutex::new(PushToShared {
                mode: initial.mode,
                vks: init_vks,
                release_delay_ms: initial.release_delay_ms.min(1000),
            }),
            Condvar::new(),
        ));

        #[cfg(windows)]
        {
            let bg = Arc::clone(&state);
            std::thread::Builder::new()
                .name("audiomix-push-to-mic".to_string())
                .spawn(move || {
                    let mut active_held = false;
                    let mut active_mode = PushToMode::Off;
                    let mut release_deadline: Option<Instant> = None;

                    loop {
                        let (mode, vks, release_delay_ms) = {
                            let (lock, cvar) = &*bg;
                            let mut guard = lock.lock().unwrap();
                            while guard.mode == PushToMode::Off || guard.vks.is_empty() {
                                if active_held {
                                    active_held = false;
                                    release_deadline = None;
                                    let prev_mode = active_mode;
                                    drop(guard);
                                    on_hold_change(prev_mode, false);
                                    guard = lock.lock().unwrap();
                                }
                                active_mode = guard.mode;
                                guard = cvar.wait(guard).unwrap();
                            }
                            (guard.mode, guard.vks.clone(), guard.release_delay_ms)
                        };

                        if mode != active_mode {
                            active_held = false;
                            release_deadline = None;
                            active_mode = mode;
                        }

                        let physically_down = unsafe {
                            vks.iter()
                                .all(|&vk| (GetAsyncKeyState(vk) as u16 & 0x8000) != 0)
                        };

                        if physically_down {
                            release_deadline = None;
                            if !active_held {
                                active_held = true;
                                on_hold_change(mode, true);
                            }
                        } else if active_held {
                            if release_delay_ms == 0 {
                                active_held = false;
                                release_deadline = None;
                                on_hold_change(mode, false);
                            } else {
                                let now = Instant::now();
                                let deadline = *release_deadline.get_or_insert_with(|| {
                                    now + Duration::from_millis(release_delay_ms as u64)
                                });
                                if now >= deadline {
                                    active_held = false;
                                    release_deadline = None;
                                    on_hold_change(mode, false);
                                }
                            }
                        }

                        std::thread::sleep(Duration::from_millis(20));
                    }
                })
                .expect("failed to spawn push-to-mic monitor thread");
        }

        #[cfg(not(windows))]
        {
            let _ = on_hold_change;
        }

        Self { state }
    }

    pub fn update(&self, cfg: &PushToConfig) -> Result<(), String> {
        let vks = parse_push_to_vks(&cfg.key)?;
        if cfg.mode != PushToMode::Off && vks.is_empty() {
            // Allow saving mode with empty key (arms automatically once user binds a key)
        }
        let (lock, cvar) = &*self.state;
        {
            let mut guard = lock.lock().unwrap();
            guard.mode = cfg.mode;
            guard.vks = vks;
            guard.release_delay_ms = cfg.release_delay_ms.min(1000);
        }
        cvar.notify_all();
        Ok(())
    }
}
