mod audio_host;
mod autostart;
mod hotkey;
mod presets;
mod sonar_import;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use audio_engine::alias_hid::{
    set_alias_hardware_mute, spawn_alias_mute_listener_with_reconnect,
};
use audio_engine::dsp::analysis::{LufsMeter, SpectrumAnalyzer, SPECTRUM_BINS, SPECTRUM_FLOOR_DB};
use audio_engine::dsp::smoother::{chatmix_gains, db_to_linear, fader_to_linear};
use audio_engine::mic_endpoint::{
    get_hardware_mic_status, set_hardware_mic_mute, set_hardware_mic_volume,
    set_windows_mic_mute_only, HardwareMicStatus, SystemMasterMonitor,
};
use audio_engine::policy_config::{
    is_virtual_audio_device_name, list_active_render_endpoints, match_virtual_cable_pairs,
    set_process_render_device, set_system_default_capture_device, set_system_default_render_device,
};
use audio_engine::protocol::{
    AppRouteEntry, AppTrimEntry, AutoLevelerConfig, AutoRouteConfig, BusId, ChannelEnhancerConfig,
    ChannelId, ChimeConfig, ChimeKind, CompressorConfig, DenoiseConfig, DuckingConfig,
    EngineCommand, EqBandConfig, GateConfig, LimiterConfig, MeterFrame, MicTestAction,
    MixerPreset, OsdConfig, OsdPosition, PushToConfig, PushToMode, SpatialConfig, TestSignalType,
    NUM_CHANNELS, NUM_EQ_BANDS,
};
use audio_engine::usbip_audio::{
    find_usbip_exe, is_process_elevated, launch_downloaded_usbip_installer,
    native_speaker_channel_index, open_usbip_download_page as open_usbip_releases_browser,
    NativeVirtualAudioHost, USBIP_DEFAULT_PORT,
};
use audio_engine::wasapi_loopback::spawn_wasapi_loopback_analyzer;
use audio_engine::wasapi_sessions::{
    classify_smart_auto_route, enumerate_and_sync, AppAudioSession, ChannelSessionTargets,
    SessionKind, WindowsMeterSampler, WindowsPeakSnapshot,
};
use audio_engine::{would_create_feedback_loop, EngineHandle};
use ringbuf::traits::Consumer;
use ringbuf::HeapCons;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};

use crate::audio_host::{enumerate_devices, AudioDeviceList, AudioSupervisor, StreamMeta};
use crate::autostart::{
    install_elevated_boot_task, is_autostart_enabled, set_autostart_enabled, spawn_focus_listener,
    SingleInstanceGuard,
};
use crate::hotkey::{
    parse_push_to_vks, poll_pressed_hotkey, GlobalHotkeyManager, HotkeyAction, PushToManager,
};
use crate::presets::{
    delete_user_preset, has_saved_session, list_all_presets, load_all_user_presets,
    load_last_session, load_preset_by_name, load_window_geometry, restore_user_presets,
    save_last_session, save_user_preset, save_window_geometry, FullBackupBundle,
    FullBackupImportResult, PresetSummary, WindowGeometry,
};
use crate::sonar_import::{
    apply_sonar_dsp_json, build_imported_preset, list_sonar_configs_for_channel,
    load_sonar_config_dsp, preview_sonar_setup, SonarConfigSummary, SonarImportOptions,
    SonarPreview,
};

struct MixerRuntime {
    preset: MixerPreset,
    handle: EngineHandle,
    supervisor: AudioSupervisor,
    stream_meta: StreamMeta,
    routes: HashMap<String, ChannelId>,
    applied_pid_devices: HashMap<u32, Option<String>>,
    /// Per-PID self-heal state `(last_heal_time, attempts)` to heal real drift once without
    /// ever looping on immovable WASAPI loopback capture sessions (e.g. Discord Clips / AEC).
    pid_heal_times: HashMap<u32, (Instant, u8)>,
    tray_dev_names: Vec<String>,
    tray_preset_names: Vec<String>,
    selected_channel: ChannelId,
    duck_media_gain: f32,
    duck_game_gain: f32,
    mini_pinned: bool,
    overlay_opened_at: Instant,
    sessions_dirty: bool,
    mic_vol_dirty: bool,
    master_sync_dirty: bool,
    preset_dirty: bool,
    last_preset_change: Instant,
}

impl MixerRuntime {
    fn mark_preset_dirty(&mut self) {
        self.preset_dirty = true;
        self.last_preset_change = Instant::now();
    }

    fn mic_target_scalar(&self) -> f32 {
        let mic = &self.preset.channels[ChannelId::Mic.index()];
        (fader_to_linear(mic.personal_fader) * db_to_linear(mic.input_gain_db)).clamp(0.0, 1.0)
    }

    fn channel_effective_outputs(&self) -> [Option<String>; NUM_CHANNELS] {
        core::array::from_fn(|i| {
            if i == ChannelId::Mic.index() {
                None
            } else if self.preset.virtual_dsp_mode || self.preset.native_virtual_speakers {
                // In Sonar Virtual DSP Mode / Native Virtual Speakers, route Windows apps to each channel's virtual sink
                self.preset
                    .channel_virtual_sinks
                    .get(i)
                    .and_then(|s| s.clone())
                    .or_else(|| self.preset.channel_virtual_sinks[0].clone())
            } else if self.preset.link_output_devices {
                self.preset
                    .personal_output_device
                    .clone()
                    .or_else(|| self.preset.channels[i].output_device.clone())
            } else {
                self.preset.channels[i]
                    .output_device
                    .clone()
                    .or_else(|| self.preset.personal_output_device.clone())
            }
        })
    }
    fn compute_session_targets(&self) -> ChannelSessionTargets {
        let any_solo = self.preset.channels.iter().any(|c| c.solo);
        let (game_cm, chat_cm) = chatmix_gains(self.preset.chatmix);
        let native_virt = self.preset.native_virtual_speakers;
        let virt = self.preset.virtual_dsp_mode || native_virt;
        let dedicated_cable_count = if native_virt {
            4
        } else if virt {
            (0..4)
                .filter(|&i| self.preset.channels[i].input_device.is_some())
                .count()
        } else {
            0
        };
        // Master Bus runs either inside AudioMix's RT Rust engine (Virtual DSP / Native Speakers)
        // OR directly on Windows' Default Render Endpoint (2-way synced with keyboard Vol+/Vol-/Mute
        // when outputs are linked) — never double-attenuate per-app sessions!
        let master_handled_externally =
            (virt && dedicated_cable_count > 0) || self.preset.link_output_devices;
        let master_lin = if master_handled_externally {
            1.0
        } else if self.preset.personal_master_mute {
            0.0
        } else {
            fader_to_linear(self.preset.personal_master_fader).min(1.0)
        };

        let mut gains = [1.0_f32; NUM_CHANNELS];
        let mut mutes = [false; NUM_CHANNELS];
        let mut pans_l = [1.0_f32; NUM_CHANNELS];
        let mut pans_r = [1.0_f32; NUM_CHANNELS];

        for ch in &self.preset.channels {
            let idx = ch.id.index();
            // When this channel has its own dedicated virtual cable or native USB/IP speaker,
            // keep Windows session volume at 1.0/unmuted so clean full-scale PCM feeds AudioMix's RT DSP chain!
            if virt
                && idx < 4
                && (native_virt || (dedicated_cable_count >= 2 && ch.input_device.is_some()))
            {
                gains[idx] = 1.0;
                mutes[idx] = false;
                pans_l[idx] = 1.0;
                pans_r[idx] = 1.0;
                continue;
            }
            let cm = match ch.id {
                ChannelId::Game => game_cm,
                ChannelId::Chat => chat_cm,
                _ => 1.0,
            };
            let solo_blocked = any_solo && !ch.solo;
            let muted = if master_handled_externally {
                // Master Mute runs in AudioMix's RT engine or Windows' default endpoint — keep per-app mute clean
                ch.personal_mute || solo_blocked
            } else {
                ch.personal_mute || self.preset.personal_master_mute || solo_blocked
            };
            // Clamp per-channel gain (fader * input_gain) to 0.0..=1.0 BEFORE applying ChatMix
            // and Master Bus so boosting a channel to +12 dB never prevents Master or ChatMix
            // from attenuating it smoothly across the full 0..100% range.
            let in_gain = db_to_linear(ch.input_gain_db.clamp(-24.0, 24.0));
            let ch_lin = (fader_to_linear(ch.personal_fader) * in_gain).clamp(0.0, 1.0);
            let duck_mult = match ch.id {
                ChannelId::Media => self.duck_media_gain,
                ChannelId::Game => self.duck_game_gain,
                _ => 1.0,
            };
            let lin = (ch_lin * cm * master_lin * duck_mult).clamp(0.0, 1.0);
            gains[idx] = lin;
            mutes[idx] = muted;

            // Balance taper for Windows IChannelAudioVolume so center (0.0) stays 1.0 / 1.0
            let pan = ch.pan.clamp(-1.0, 1.0);
            pans_l[idx] = if pan > 0.0 { (1.0 - pan).clamp(0.0, 1.0) } else { 1.0 };
            pans_r[idx] = if pan < 0.0 { (1.0 + pan).clamp(0.0, 1.0) } else { 1.0 };
        }

        let mut app_trims = HashMap::with_capacity(self.preset.app_trims.len());
        for t in &self.preset.app_trims {
            app_trims.insert(
                t.process_name.to_ascii_lowercase(),
                (t.volume.clamp(0.0, 1.0), t.muted),
            );
        }

        ChannelSessionTargets {
            gains,
            mutes,
            pans_l,
            pans_r,
            master_gain: master_lin,
            master_mute: if master_handled_externally {
                false
            } else {
                self.preset.personal_master_mute
            },
            app_trims,
        }
    }

    fn rebuild_routes_map(&mut self) {
        self.routes.clear();
        for entry in &self.preset.app_routes {
            self.routes
                .insert(entry.process_name.to_ascii_lowercase(), entry.channel);
        }
        self.sessions_dirty = true;
    }
}

struct AppState {
    runtime: Arc<Mutex<MixerRuntime>>,
    meter_rx: Arc<Mutex<HeapCons<MeterFrame>>>,
    tap_rx: Arc<Mutex<HeapCons<[f32; 5]>>>,
    native_host: Arc<NativeVirtualAudioHost>,
    hotkey_mgr: Mutex<Option<GlobalHotkeyManager>>,
    push_to_mgr: Mutex<Option<PushToManager>>,
    rebuild_lock: Mutex<()>,
    mic_mute_lock: Mutex<()>,
    /// Tracks last mic mute state synced by AudioMix (0 = unknown, 1 = live, 2 = muted)
    /// so the 350 ms Windows poller never writes redundant HID reports back after a tap.
    last_synced_mic_muted: AtomicU8,
    cleaned_up: AtomicBool,
    osd_seq: Arc<AtomicU64>,
}

impl AppState {
    fn rebuild_audio(&self) {
        // Serialize concurrent rebuilds (UI changes, hotplug loop, boot auto-attach) and
        // release `self.runtime` BEFORE blocking on WASAPI stream teardown/creation so UI
        // commands, hotkeys, and telemetry never stall or install stale handles.
        let _rebuild_guard = self.rebuild_lock.lock().unwrap();
        let (supervisor, preset_snapshot) = {
            let rt = self.runtime.lock().unwrap();
            (rt.supervisor.clone(), rt.preset.clone())
        };
        let rebuilt = supervisor.rebuild(&preset_snapshot);
        if let Ok((new_meta, mut new_handle, new_meter_rx, new_tap_rx)) = rebuilt {
            {
                let mut rx_guard = self.meter_rx.lock().unwrap();
                *rx_guard = new_meter_rx;
            }
            {
                let mut tap_guard = self.tap_rx.lock().unwrap();
                *tap_guard = new_tap_rx;
            }
            {
                let mut rt = self.runtime.lock().unwrap();
                let sel = rt.selected_channel;
                let latest_preset = rt.preset.clone();
                new_handle.push_preset(&latest_preset);
                new_handle.send(EngineCommand::SetSelectedChannel { ch: sel });
                rt.stream_meta = new_meta;
                rt.handle = new_handle;
            }
        }
    }
}

/// Broadcast updated `MixerPreset` silently to all other windows (Main <-> Overlay/Mini)
/// so edits in one window stay live-synced without triggering a "Loaded preset" toast.
fn emit_state_sync(app: &AppHandle, preset: &MixerPreset, skip_label: Option<&str>) {
    for label in ["main", "overlay"] {
        if skip_label == Some(label) {
            continue;
        }
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.emit("mixer://state-sync", preset);
        }
    }
}

/// Idempotent teardown routine run on Tray Quit, `RunEvent::Exit`, and in-app updater launch.
fn cleanup_on_exit(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if state.cleaned_up.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(win) = app.get_webview_window("main") {
        capture_and_save_window_geometry(&win.as_ref().window());
    }
    let p = state.runtime.lock().unwrap().preset.clone();
    save_last_session(&p);
    // If Push-to-Talk was armed, unmute hardware mic on quit so the user isn't left muted
    if p.push_to.mode == PushToMode::PushToTalk
        && !parse_push_to_vks(&p.push_to.key)
            .unwrap_or_default()
            .is_empty()
    {
        let mic_dev = p.channels[ChannelId::Mic.index()].input_device.as_deref();
        let _ = set_hardware_mic_mute(mic_dev, false);
    }
    // Restore physical speakers as Windows default so audio never goes silent after exiting AudioMix
    if p.virtual_dsp_mode || p.native_virtual_speakers {
        if let Some(phys) = p
            .personal_output_device
            .as_deref()
            .filter(|d| !is_virtual_audio_device_name(d))
        {
            let _ = set_system_default_render_device(phys);
        }
    }
    if p.native_virtual_speakers {
        state.native_host.detach_all();
        state.native_host.clear_all_producers();
        state.native_host.stop_server();
    }
}

#[tauri::command]
fn get_mini_pinned(state: State<'_, AppState>) -> bool {
    state.runtime.lock().unwrap().mini_pinned
}

#[tauri::command]
fn set_selected_channel(state: State<'_, AppState>, channel: ChannelId) {
    let mut rt = state.runtime.lock().unwrap();
    rt.selected_channel = channel;
    rt.handle.send(EngineCommand::SetSelectedChannel { ch: channel });
}

#[tauri::command]
fn get_mixer_state(state: State<'_, AppState>) -> MixerPreset {
    state.runtime.lock().unwrap().preset.clone()
}

#[tauri::command]
fn list_audio_devices(state: State<'_, AppState>) -> AudioDeviceList {
    let (inputs, outputs) = enumerate_devices();
    let out_names: Vec<String> = outputs.iter().map(|d| d.name.clone()).collect();
    let in_names: Vec<String> = inputs.iter().map(|d| d.name.clone()).collect();
    let virtual_cables = match_virtual_cable_pairs(&out_names, &in_names);
    let native_virtual = state.native_host.status();
    let rt = state.runtime.lock().unwrap();
    AudioDeviceList {
        inputs,
        outputs,
        virtual_cables,
        native_virtual,
        engine_sample_rate: rt.stream_meta.sample_rate,
        active_personal_output: rt.stream_meta.active_personal_output.clone(),
        active_stream_output: rt.stream_meta.active_stream_output.clone(),
        stream_healthy: !rt.stream_meta.device_error.load(Ordering::Relaxed),
    }
}

#[tauri::command]
fn list_app_sessions(state: State<'_, AppState>) -> Vec<AppAudioSession> {
    let (routes, targets) = {
        let rt = state.runtime.lock().unwrap();
        (rt.routes.clone(), rt.compute_session_targets())
    };
    enumerate_and_sync(&routes, Some(&targets))
}

fn endpoint_name_matches_target(actual_friendly: &str, target_display: &str) -> bool {
    let a = actual_friendly.trim();
    let t = target_display.trim();
    if a.eq_ignore_ascii_case(t) {
        return true;
    }
    // Strip optional duplicate-monitor disambiguation suffix (" #1", " #2", etc.)
    if let Some((prefix, suffix)) = t.rsplit_once(" #") {
        if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
            return a.eq_ignore_ascii_case(prefix.trim());
        }
    }
    false
}

/// Route Windows audio sessions (per-PID) to their assigned channel's chosen playback device.
/// Verifies live `active_endpoints` on every poll so if Windows PnP / driver re-attach ever drops
/// a running app onto the wrong virtual speaker (e.g. Firefox landing on Aux instead of Media),
/// AudioMix self-heals it back onto its assigned channel — while strictly capping retries so
/// WASAPI loopback capture sessions (like Discord Clips / Echo Cancellation on Game) never
/// trigger repeated device-change resets that kill microphone capture.
fn sync_windows_app_endpoints(
    sessions: &[AppAudioSession],
    channel_outputs: &[Option<String>; NUM_CHANNELS],
    cache: &mut HashMap<u32, Option<String>>,
    heal_state: &mut HashMap<u32, (Instant, u8)>,
    force_all_assigned: bool,
) {
    const MAX_DRIFT_HEALS_PER_PID: u8 = 1;

    // Prune closed PIDs so Windows PID recycling never hits a stale route cache entry
    let live_pids: std::collections::HashSet<u32> = sessions
        .iter()
        .filter(|s| s.kind == SessionKind::Playback)
        .flat_map(|s| s.all_pids.iter().copied())
        .filter(|&pid| pid != 0)
        .collect();
    cache.retain(|pid, _| live_pids.contains(pid));
    heal_state.retain(|pid, _| live_pids.contains(pid));

    if force_all_assigned {
        heal_state.clear();
    }

    let now = Instant::now();
    for s in sessions {
        if s.kind != SessionKind::Playback {
            continue;
        }
        let Some(ch) = s.assigned_channel else {
            continue;
        };
        let target_dev = &channel_outputs[ch.index()];

        // Only consider a session drifted when NONE of its active endpoints match its target.
        // Apps like Discord or OBS can legitimately hold a secondary WASAPI loopback session
        // on another virtual speaker (e.g. Game) while playing voice on Chat.
        let on_target = target_dev
            .as_deref()
            .map(|tgt| {
                s.active_endpoints
                    .iter()
                    .any(|ep| endpoint_name_matches_target(ep, tgt))
            })
            .unwrap_or(false);
        let drifted = target_dev.is_some() && !s.active_endpoints.is_empty() && !on_target;

        for &pid in &s.all_pids {
            if pid == 0 {
                continue;
            }
            let cache_miss = cache.get(&pid).map(|prev| prev != target_dev).unwrap_or(true);
            if cache_miss {
                heal_state.remove(&pid);
            }
            let heal_due = drifted
                && match heal_state.get(&pid) {
                    None => true,
                    Some(&(last_t, attempts)) => {
                        attempts < MAX_DRIFT_HEALS_PER_PID
                            && now.duration_since(last_t) >= Duration::from_secs(3)
                    }
                };
            let needs_update = force_all_assigned || cache_miss || heal_due;
            if needs_update {
                if set_process_render_device(pid, target_dev.as_deref()).is_ok() {
                    cache.insert(pid, target_dev.clone());
                    if drifted && !force_all_assigned && !cache_miss {
                        let next_attempts = heal_state
                            .get(&pid)
                            .map(|&(_, n)| n.saturating_add(1))
                            .unwrap_or(1);
                        heal_state.insert(pid, (now, next_attempts));
                    }
                }
            }
        }
    }
}

/// Automatically assign newly detected unassigned playback apps based on the user's
/// `AutoRouteConfig` (Steam/Epic/Riot/Battle.net/Xbox games -> GAME, browsers & music -> MEDIA,
/// voice apps -> CHAT), skipping hidden or manually unassigned apps.
fn apply_smart_auto_routes(
    rt: &mut MixerRuntime,
    sessions: &mut [AppAudioSession],
) -> Vec<(String, ChannelId)> {
    let cfg = rt.preset.auto_route;
    if !cfg.enabled {
        return Vec::new();
    }
    let mut newly_routed = Vec::new();
    for s in sessions.iter_mut() {
        if s.kind != SessionKind::Playback || s.assigned_channel.is_some() {
            continue;
        }
        let is_hidden = rt
            .preset
            .hidden_apps
            .iter()
            .any(|h| h.eq_ignore_ascii_case(&s.process_name));
        let is_ignored = rt
            .preset
            .auto_route_ignored
            .iter()
            .any(|h| h.eq_ignore_ascii_case(&s.process_name));
        if is_hidden || is_ignored {
            continue;
        }
        if let Some(ch) = classify_smart_auto_route(&s.process_name, &s.exe_path, &cfg) {
            if !rt
                .preset
                .app_routes
                .iter()
                .any(|r| r.process_name.eq_ignore_ascii_case(&s.process_name))
            {
                rt.preset.app_routes.push(AppRouteEntry {
                    process_name: s.process_name.clone(),
                    channel: ch,
                });
            }
            rt.routes
                .insert(s.process_name.to_ascii_lowercase(), ch);
            s.assigned_channel = Some(ch);
            newly_routed.push((s.display_name.clone(), ch));
        }
    }
    if !newly_routed.is_empty() {
        rt.sessions_dirty = true;
        rt.mark_preset_dirty();
    }
    newly_routed
}

#[tauri::command]
fn set_auto_route(state: State<'_, AppState>, config: AutoRouteConfig) -> MixerPreset {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.auto_route = config;
    if config.enabled {
        rt.sessions_dirty = true;
    }
    let copy = rt.preset.clone();
    save_last_session(&copy);
    copy
}

#[tauri::command]
fn clear_auto_route_ignored(state: State<'_, AppState>) -> MixerPreset {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.auto_route_ignored.clear();
    if rt.preset.auto_route.enabled {
        rt.sessions_dirty = true;
    }
    let copy = rt.preset.clone();
    save_last_session(&copy);
    copy
}

#[tauri::command]
fn set_app_route(
    state: State<'_, AppState>,
    process_name: String,
    channel: Option<ChannelId>,
) -> Vec<AppAudioSession> {
    let (routes, targets, ch_outputs) = {
        let mut rt = state.runtime.lock().unwrap();
        rt.preset
            .app_routes
            .retain(|r| !r.process_name.eq_ignore_ascii_case(&process_name));
        rt.preset
            .auto_route_ignored
            .retain(|p| !p.eq_ignore_ascii_case(&process_name));
        if let Some(ch) = channel {
            rt.preset.app_routes.push(AppRouteEntry {
                process_name: process_name.clone(),
                channel: ch,
            });
        } else {
            // Remember manual unassignment so Smart Auto-Route won't fight the user
            rt.preset.auto_route_ignored.push(process_name.clone());
        }
        rt.rebuild_routes_map();
        save_last_session(&rt.preset);
        (
            rt.routes.clone(),
            rt.compute_session_targets(),
            rt.channel_effective_outputs(),
        )
    };
    let sessions = enumerate_and_sync(&routes, Some(&targets));

    // Apply Windows per-app playback endpoint routing immediately for the dragged/assigned app
    {
        let mut rt = state.runtime.lock().unwrap();
        for s in &sessions {
            if s.kind == SessionKind::Playback
                && s.process_name.eq_ignore_ascii_case(&process_name)
            {
                let target_dev = channel
                    .map(|ch| ch_outputs[ch.index()].clone())
                    .unwrap_or(None);
                for &pid in &s.all_pids {
                    if pid == 0 {
                        continue;
                    }
                    if set_process_render_device(pid, target_dev.as_deref()).is_ok() {
                        if channel.is_some() {
                            rt.applied_pid_devices.insert(pid, target_dev.clone());
                        } else {
                            rt.applied_pid_devices.remove(&pid);
                        }
                    }
                }
            }
        }
    }

    sessions
}

#[tauri::command]
fn set_app_trim(state: State<'_, AppState>, process_name: String, volume: f32, muted: bool) {
    let clamped_vol = volume.clamp(0.0, 1.0);
    let mut rt = state.runtime.lock().unwrap();
    rt.preset
        .app_trims
        .retain(|t| !t.process_name.eq_ignore_ascii_case(&process_name));
    if clamped_vol < 0.995 || muted {
        rt.preset.app_trims.push(AppTrimEntry {
            process_name,
            volume: clamped_vol,
            muted,
        });
    }
    // Coalesce rapid slider drags on the 40 Hz background session worker (zero COM pile-up)
    rt.sessions_dirty = true;
    rt.mark_preset_dirty();
}

#[tauri::command]
fn set_channel_input_gain(state: State<'_, AppState>, channel: ChannelId, db: f32) {
    let mut rt = state.runtime.lock().unwrap();
    let clamped = db.clamp(-24.0, 24.0);
    rt.preset.channels[channel.index()].input_gain_db = clamped;
    if channel == ChannelId::Mic {
        rt.mic_vol_dirty = true;
    } else {
        rt.sessions_dirty = true;
    }
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetInputGain {
        ch: channel,
        db: clamped,
    });
}

#[tauri::command]
fn set_channel_fader(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    channel: ChannelId,
    bus: BusId,
    fader: f32,
) {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        let clamped = fader.clamp(0.0, 1.0);
        let ch = &mut rt.preset.channels[channel.index()];
        match bus {
            BusId::Personal => {
                ch.personal_fader = clamped;
                if channel == ChannelId::Mic {
                    rt.mic_vol_dirty = true;
                } else {
                    rt.sessions_dirty = true;
                }
            }
            BusId::Stream => ch.stream_fader = clamped,
        }
        rt.mark_preset_dirty();
        rt.handle.send(EngineCommand::SetBusFader {
            ch: channel,
            bus,
            fader: clamped,
        });
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
}

#[tauri::command]
fn get_mic_hardware_status(state: State<'_, AppState>) -> HardwareMicStatus {
    let mic_dev = state.runtime.lock().unwrap().preset.channels[ChannelId::Mic.index()]
        .input_device
        .clone();
    get_hardware_mic_status(mic_dev.as_deref())
}

#[tauri::command]
fn set_mic_hardware_mute(
    app: AppHandle,
    state: State<'_, AppState>,
    muted: bool,
) -> Result<HardwareMicStatus, String> {
    let _mute_guard = state.mic_mute_lock.lock().unwrap();
    let mic_dev = {
        let rt = state.runtime.lock().unwrap();
        rt.preset.channels[ChannelId::Mic.index()]
            .input_device
            .clone()
    };
    let status = set_hardware_mic_mute(mic_dev.as_deref(), muted)?;
    state
        .last_synced_mic_muted
        .store(if status.muted { 2 } else { 1 }, Ordering::Release);
    {
        let mut rt = state.runtime.lock().unwrap();
        // Keep Mic Stream bus mirrored to actual hardware mic state
        rt.preset.channels[ChannelId::Mic.index()].stream_mute = status.muted;
        rt.handle.send(EngineCommand::SetBusMute {
            ch: ChannelId::Mic,
            bus: BusId::Stream,
            muted: status.muted,
        });
    }
    let _ = app.emit("mixer://mic-hw-status", status.clone());
    play_chime_if_enabled(
        &state,
        if status.muted {
            ChimeKind::MuteOn
        } else {
            ChimeKind::MuteOff
        },
    );
    refresh_tray_ui(&app, Some(status.muted));
    Ok(status)
}

#[tauri::command]
fn set_channel_mute(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    channel: ChannelId,
    bus: BusId,
    muted: bool,
) {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        let ch = &mut rt.preset.channels[channel.index()];
        match bus {
            BusId::Personal => {
                ch.personal_mute = muted;
                rt.sessions_dirty = true;
            }
            BusId::Stream => ch.stream_mute = muted,
        }
        rt.handle.send(EngineCommand::SetBusMute {
            ch: channel,
            bus,
            muted,
        });
        rt.mark_preset_dirty();
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
}

#[tauri::command]
fn set_channel_pan(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    channel: ChannelId,
    pan: f32,
) {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        let clamped = pan.clamp(-1.0, 1.0);
        rt.preset.channels[channel.index()].pan = clamped;
        rt.sessions_dirty = true;
        rt.mark_preset_dirty();
        rt.handle.send(EngineCommand::SetPan {
            ch: channel,
            pan: clamped,
        });
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
}

#[tauri::command]
fn set_channel_solo(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    channel: ChannelId,
    solo: bool,
) {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        rt.preset.channels[channel.index()].solo = solo;
        rt.sessions_dirty = true;
        rt.mark_preset_dirty();
        rt.handle.send(EngineCommand::SetSolo { ch: channel, solo });
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
}

#[tauri::command]
fn set_master_fader(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    bus: BusId,
    fader: f32,
) {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        let clamped = fader.clamp(0.0, 1.0);
        match bus {
            BusId::Personal => {
                rt.preset.personal_master_fader = clamped;
                rt.sessions_dirty = true;
                rt.master_sync_dirty = true;
            }
            BusId::Stream => rt.preset.stream_master_fader = clamped,
        }
        rt.mark_preset_dirty();
        rt.handle.send(EngineCommand::SetMasterFader {
            bus,
            fader: clamped,
        });
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
}

#[tauri::command]
fn set_master_mute(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    bus: BusId,
    muted: bool,
) {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        match bus {
            BusId::Personal => {
                rt.preset.personal_master_mute = muted;
                rt.sessions_dirty = true;
                rt.master_sync_dirty = true;
            }
            BusId::Stream => rt.preset.stream_master_mute = muted,
        }
        rt.mark_preset_dirty();
        rt.handle.send(EngineCommand::SetMasterMute { bus, muted });
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
}

#[tauri::command]
fn set_chatmix(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    value: f32,
) {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        let clamped = value.clamp(-1.0, 1.0);
        rt.preset.chatmix = clamped;
        rt.sessions_dirty = true;
        rt.mark_preset_dirty();
        rt.handle.send(EngineCommand::SetChatMix { value: clamped });
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
}

#[tauri::command]
fn set_streamer_mode(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    enabled: bool,
) {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        rt.preset.streamer_mode = enabled;
        // If Mic was soloed in Streamer Mode, clear mic.solo when leaving Streamer Mode so
        // playback channels aren't stranded muted with no visible SOLO button on MIC.
        if !enabled && rt.preset.channels[ChannelId::Mic.index()].solo {
            rt.preset.channels[ChannelId::Mic.index()].solo = false;
            rt.sessions_dirty = true;
            rt.handle.send(EngineCommand::SetSolo {
                ch: ChannelId::Mic,
                solo: false,
            });
        }
        rt.handle.send(EngineCommand::SetStreamerMode { enabled });
        save_last_session(&rt.preset);
        rt.preset.clone()
    };
    state.rebuild_audio();
    emit_state_sync(&app, &snapshot, Some(window.label()));
}

#[tauri::command]
fn set_eq_enabled(state: State<'_, AppState>, channel: ChannelId, enabled: bool) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].eq_enabled = enabled;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetEqEnabled {
        ch: channel,
        enabled,
    });
}

#[tauri::command]
fn set_eq_band(
    state: State<'_, AppState>,
    channel: ChannelId,
    band_index: usize,
    config: EqBandConfig,
) {
    let mut rt = state.runtime.lock().unwrap();
    if band_index < rt.preset.channels[channel.index()].eq_bands.len() {
        rt.preset.channels[channel.index()].eq_bands[band_index] = config;
        rt.mark_preset_dirty();
        rt.handle.send_eq_band(channel, band_index, &config);
    }
}

#[tauri::command]
fn set_eq_bands(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    channel: ChannelId,
    bands: Vec<EqBandConfig>,
) -> MixerPreset {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        let ch = &mut rt.preset.channels[channel.index()];
        for (i, cfg) in bands.into_iter().take(NUM_EQ_BANDS).enumerate() {
            ch.eq_bands[i] = cfg;
        }
        let updated = ch.eq_bands;
        for (i, cfg) in updated.iter().enumerate() {
            rt.handle.send_eq_band(channel, i, cfg);
        }
        save_last_session(&rt.preset);
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
    snapshot
}

#[tauri::command]
fn toggle_eq_ab(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    channel: ChannelId,
) -> MixerPreset {
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        let ch = &mut rt.preset.channels[channel.index()];
        let prev_active = ch.eq_bands;
        let next_active = ch.eq_bands_alt.unwrap_or_else(|| {
            let mut flat = prev_active;
            for b in flat.iter_mut() {
                b.gain_db = 0.0;
            }
            flat
        });
        ch.eq_bands_alt = Some(prev_active);
        ch.eq_bands = next_active;
        ch.eq_ab_slot = ch.eq_ab_slot.toggled();
        let active_bands = ch.eq_bands;
        for (i, cfg) in active_bands.iter().enumerate() {
            rt.handle.send_eq_band(channel, i, cfg);
        }
        save_last_session(&rt.preset);
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
    snapshot
}

#[tauri::command]
fn set_gate(state: State<'_, AppState>, channel: ChannelId, config: GateConfig) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].gate = config;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetGate {
        ch: channel,
        config,
    });
}

#[tauri::command]
fn set_compressor(state: State<'_, AppState>, channel: ChannelId, config: CompressorConfig) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].compressor = config;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetCompressor {
        ch: channel,
        config,
    });
}

#[tauri::command]
fn set_limiter(state: State<'_, AppState>, channel: ChannelId, config: LimiterConfig) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].limiter = config;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetLimiter {
        ch: channel,
        config,
    });
}

#[tauri::command]
fn set_denoise(state: State<'_, AppState>, channel: ChannelId, config: DenoiseConfig) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].denoise = config;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetDenoise {
        ch: channel,
        config,
    });
}

#[tauri::command]
fn set_enhancer(state: State<'_, AppState>, channel: ChannelId, config: ChannelEnhancerConfig) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].enhancer = config;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetEnhancer {
        ch: channel,
        config,
    });
}

#[tauri::command]
fn set_spatial(state: State<'_, AppState>, channel: ChannelId, config: SpatialConfig) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].spatial = config;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetSpatial {
        ch: channel,
        config,
    });
}

#[tauri::command]
fn set_leveler(state: State<'_, AppState>, channel: ChannelId, config: AutoLevelerConfig) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].leveler = config;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetLeveler {
        ch: channel,
        config,
    });
}

#[tauri::command]
fn set_mic_sidetone_gain(state: State<'_, AppState>, gain: f32) {
    let clamped = gain.clamp(0.0, 1.0);
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.mic_sidetone_gain = clamped;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetMicSidetoneGain { gain: clamped });
}

#[tauri::command]
fn control_mic_test(state: State<'_, AppState>, action: MicTestAction) {
    // Mic Shared Mode capture is kept open continuously; only rebuild if the mic was
    // hot-plugged after startup and no capture stream is open yet.
    let needs_rebuild = {
        let rt = state.runtime.lock().unwrap();
        action == MicTestAction::StartRecord && !rt.stream_meta.mic_capture_active
    };

    if needs_rebuild {
        state.rebuild_audio();
    }

    let mut rt = state.runtime.lock().unwrap();
    rt.handle.send(EngineCommand::MicTest(action));
}

#[tauri::command]
fn set_chime_config(state: State<'_, AppState>, config: ChimeConfig) -> MixerPreset {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.chimes = ChimeConfig {
        enabled: config.enabled,
        volume: config.volume.clamp(0.0, 1.0),
        on_mic_mute: config.on_mic_mute,
        on_output_switch: config.on_output_switch,
        on_profile_change: config.on_profile_change,
    };
    let copy = rt.preset.clone();
    save_last_session(&copy);
    copy
}

#[tauri::command]
fn preview_chime(state: State<'_, AppState>, kind: ChimeKind) {
    let mut rt = state.runtime.lock().unwrap();
    let vol = rt.preset.chimes.volume.clamp(0.15, 1.0);
    rt.handle.send(EngineCommand::PlayChime { kind, volume: vol });
}

#[tauri::command]
fn set_osd_config(state: State<'_, AppState>, config: OsdConfig) -> MixerPreset {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.osd = OsdConfig {
        enabled: config.enabled,
        position: config.position,
        duration_ms: config.duration_ms.clamp(800, 4000),
    };
    let copy = rt.preset.clone();
    save_last_session(&copy);
    copy
}

#[tauri::command]
fn preview_osd_toast(app: AppHandle, state: State<'_, AppState>) {
    show_osd_toast(
        &app,
        &state,
        "AudioMix OSD Active",
        "Click-through · Never steals game focus",
        "#38bdf8",
        "info",
        true,
    );
}

#[tauri::command]
fn set_ducking(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    config: DuckingConfig,
) -> MixerPreset {
    let copy = {
        let mut rt = state.runtime.lock().unwrap();
        rt.preset.ducking = config;
        if !config.enabled {
            rt.duck_media_gain = 1.0;
            rt.duck_game_gain = 1.0;
            rt.handle.send(EngineCommand::SetDuckingGain {
                media_gain: 1.0,
                game_gain: 1.0,
            });
            rt.sessions_dirty = true;
        }
        let copy = rt.preset.clone();
        save_last_session(&copy);
        copy
    };
    emit_state_sync(&app, &copy, Some(window.label()));
    copy
}

#[tauri::command]
fn set_test_signal(state: State<'_, AppState>, channel: ChannelId, signal: TestSignalType) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].test_signal = signal;
    rt.handle.send(EngineCommand::SetTestSignal {
        ch: channel,
        signal,
    });
}

#[tauri::command]
fn set_channel_input_device(
    app: AppHandle,
    state: State<'_, AppState>,
    channel: ChannelId,
    device: Option<String>,
) -> Result<AudioDeviceList, String> {
    {
        let mut rt = state.runtime.lock().unwrap();
        let outs = [
            rt.stream_meta.active_personal_output.as_deref(),
            rt.stream_meta.active_stream_output.as_deref(),
            rt.preset.personal_output_device.as_deref(),
            rt.preset.stream_output_device.as_deref(),
        ];
        if would_create_feedback_loop(device.as_deref(), &outs) {
            return Err(
                "Blocked routing: assigning this virtual device as an input would create an audio feedback loop with an active output bus."
                    .to_string(),
            );
        }
        rt.preset.channels[channel.index()].input_device = device;
        save_last_session(&rt.preset);
    }
    state.rebuild_audio();
    let _ = app.emit("mixer://devices-changed", ());
    refresh_tray_ui(&app, None);
    Ok(list_audio_devices(state))
}

#[tauri::command]
fn set_channel_output_device(
    app: AppHandle,
    state: State<'_, AppState>,
    channel: ChannelId,
    device: Option<String>,
) -> Result<MixerPreset, String> {
    if channel == ChannelId::Mic {
        return Err("Mic uses an input device rather than a playback output device.".to_string());
    }
    let (is_linked, is_virt) = {
        let rt = state.runtime.lock().unwrap();
        if rt.preset.virtual_dsp_mode || rt.preset.native_virtual_speakers {
            if let Some(d) = device.as_deref() {
                if is_virtual_audio_device_name(d) {
                    return Err(
                        "Cannot use a virtual speaker or cable as the physical output while Virtual DSP Mode is active (would cause an audio feedback loop)."
                            .to_string(),
                    );
                }
            }
        }
        for ch in &rt.preset.channels {
            if would_create_feedback_loop(ch.input_device.as_deref(), &[device.as_deref()]) {
                return Err(format!(
                    "Blocked routing: output device would create an audio feedback loop with {} channel input.",
                    ch.id.label()
                ));
            }
        }
        (
            rt.preset.link_output_devices,
            rt.preset.virtual_dsp_mode || rt.preset.native_virtual_speakers,
        )
    };

    // 1. Validate & switch Windows' system default playback endpoint BEFORE mutating state
    if is_linked && !is_virt {
        if let Some(dev_name) = device.as_deref() {
            set_system_default_render_device(dev_name)?;
        }
    }

    let (updated, routes, targets, ch_outputs) = {
        let mut rt = state.runtime.lock().unwrap();
        if is_linked {
            rt.preset.personal_output_device = device.clone();
            for ch_id in [ChannelId::Game, ChannelId::Chat, ChannelId::Media, ChannelId::Aux] {
                rt.preset.channels[ch_id.index()].output_device = device.clone();
            }
        } else {
            rt.preset.channels[channel.index()].output_device = device.clone();
            if channel == ChannelId::Game {
                rt.preset.personal_output_device = device.clone();
            }
        }
        save_last_session(&rt.preset);
        (
            rt.preset.clone(),
            rt.routes.clone(),
            rt.compute_session_targets(),
            rt.channel_effective_outputs(),
        )
    };

    // 2. Also update Windows per-app playback endpoints for all apps routed to the affected channel(s)
    let sessions = enumerate_and_sync(&routes, Some(&targets));
    {
        let mut rt = state.runtime.lock().unwrap();
        let rt_ref = &mut *rt;
        sync_windows_app_endpoints(
            &sessions,
            &ch_outputs,
            &mut rt_ref.applied_pid_devices,
            &mut rt_ref.pid_heal_times,
            true,
        );
    }

    state.rebuild_audio();
    let _ = app.emit("mixer://devices-changed", ());
    refresh_tray_ui(&app, None);
    Ok(updated)
}

#[tauri::command]
fn set_link_output_devices(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<MixerPreset, String> {
    let (unified_dev, is_virt) = {
        let rt = state.runtime.lock().unwrap();
        let unified = if enabled {
            rt.preset.channels[ChannelId::Game.index()]
                .output_device
                .clone()
                .or_else(|| rt.preset.personal_output_device.clone())
        } else {
            None
        };
        (
            unified,
            rt.preset.virtual_dsp_mode || rt.preset.native_virtual_speakers,
        )
    };

    if enabled && !is_virt {
        if let Some(dev_name) = unified_dev.as_deref() {
            set_system_default_render_device(dev_name)?;
        }
    }

    let (updated, needs_rebuild, routes, targets, ch_outputs) = {
        let mut rt = state.runtime.lock().unwrap();
        rt.preset.link_output_devices = enabled;
        let mut rebuild = false;
        if enabled {
            rt.preset.personal_output_device = unified_dev.clone();
            for ch_id in [ChannelId::Game, ChannelId::Chat, ChannelId::Media, ChannelId::Aux] {
                if rt.preset.channels[ch_id.index()].output_device != unified_dev {
                    rt.preset.channels[ch_id.index()].output_device = unified_dev.clone();
                    rebuild = true;
                }
            }
        }
        save_last_session(&rt.preset);
        (
            rt.preset.clone(),
            rebuild,
            rt.routes.clone(),
            rt.compute_session_targets(),
            rt.channel_effective_outputs(),
        )
    };

    if enabled {
        let sessions = enumerate_and_sync(&routes, Some(&targets));
        let mut rt = state.runtime.lock().unwrap();
        let rt_ref = &mut *rt;
        sync_windows_app_endpoints(
            &sessions,
            &ch_outputs,
            &mut rt_ref.applied_pid_devices,
            &mut rt_ref.pid_heal_times,
            true,
        );
    }

    if needs_rebuild {
        state.rebuild_audio();
    }
    Ok(updated)
}

#[tauri::command]
fn set_output_device(
    app: AppHandle,
    state: State<'_, AppState>,
    bus: BusId,
    device: Option<String>,
) -> Result<AudioDeviceList, String> {
    let apply_sys_default = {
        let rt = state.runtime.lock().unwrap();
        for ch in &rt.preset.channels {
            if would_create_feedback_loop(ch.input_device.as_deref(), &[device.as_deref()]) {
                return Err(format!(
                    "Blocked routing: output device would create an audio feedback loop with {} channel input.",
                    ch.id.label()
                ));
            }
        }
        match bus {
            BusId::Personal => {
                if rt.preset.virtual_dsp_mode || rt.preset.native_virtual_speakers {
                    if let Some(d) = device.as_deref() {
                        if is_virtual_audio_device_name(d) {
                            return Err(
                                "Cannot set a virtual speaker or cable as Personal physical output while Virtual DSP Mode is active."
                                    .to_string(),
                            );
                        }
                    }
                }
                rt.preset.link_output_devices
                    && !(rt.preset.virtual_dsp_mode || rt.preset.native_virtual_speakers)
            }
            BusId::Stream => false,
        }
    };

    // Switch Windows default endpoint BEFORE mutating & persisting rt.preset
    if apply_sys_default {
        if let Some(dev_name) = device.as_deref() {
            set_system_default_render_device(dev_name)?;
        }
    }

    let (routes, targets, ch_outputs) = {
        let mut rt = state.runtime.lock().unwrap();
        match bus {
            BusId::Personal => {
                rt.preset.personal_output_device = device.clone();
                if rt.preset.link_output_devices {
                    for ch_id in
                        [ChannelId::Game, ChannelId::Chat, ChannelId::Media, ChannelId::Aux]
                    {
                        rt.preset.channels[ch_id.index()].output_device = device.clone();
                    }
                }
            }
            BusId::Stream => rt.preset.stream_output_device = device.clone(),
        }
        save_last_session(&rt.preset);
        (
            rt.routes.clone(),
            rt.compute_session_targets(),
            rt.channel_effective_outputs(),
        )
    };

    if apply_sys_default {
        let sessions = enumerate_and_sync(&routes, Some(&targets));
        let mut rt = state.runtime.lock().unwrap();
        let rt_ref = &mut *rt;
        sync_windows_app_endpoints(
            &sessions,
            &ch_outputs,
            &mut rt_ref.applied_pid_devices,
            &mut rt_ref.pid_heal_times,
            true,
        );
    }

    state.rebuild_audio();
    let _ = app.emit("mixer://devices-changed", ());
    refresh_tray_ui(&app, None);
    Ok(list_audio_devices(state))
}

#[tauri::command]
fn list_presets() -> Vec<PresetSummary> {
    list_all_presets()
}

fn apply_preset_by_name(state: &AppState, name: &str) -> Result<MixerPreset, String> {
    let loaded = load_preset_by_name(name)?;
    let (preset_copy, needs_audio_rebuild) = {
        let mut rt = state.runtime.lock().unwrap();
        // Preserve active device bindings, custom app routes, hidden apps, and UI prefs
        let prev_mic_capture =
            !rt.preset.channels[ChannelId::Mic.index()].personal_mute || rt.preset.streamer_mode;
        let link_outs = rt.preset.link_output_devices;
        let personal_dev = rt.preset.personal_output_device.clone();
        let stream_dev = rt.preset.stream_output_device.clone();
        let existing_routes = rt.preset.app_routes.clone();
        let existing_trims = rt.preset.app_trims.clone();
        let existing_hidden = rt.preset.hidden_apps.clone();
        let show_test_gen = rt.preset.show_test_gen;
        let existing_ducking = rt.preset.ducking;
        let existing_virt_mode = rt.preset.virtual_dsp_mode;
        let existing_native_virt = rt.preset.native_virtual_speakers;
        let existing_virt_sinks = rt.preset.channel_virtual_sinks.clone();
        let existing_hotkey = rt.preset.overlay_hotkey.clone();
        let existing_extra_hotkeys = rt.preset.extra_hotkeys.clone();
        let existing_quick_a = rt.preset.quick_output_a.clone();
        let existing_quick_b = rt.preset.quick_output_b.clone();
        let existing_auto_route = rt.preset.auto_route;
        let existing_auto_ignored = rt.preset.auto_route_ignored.clone();
        let existing_push_to = rt.preset.push_to.clone();
        let existing_osd = rt.preset.osd;
        let existing_chimes = rt.preset.chimes;
        let existing_sidetone = rt.preset.mic_sidetone_gain;
        let existing_mic_stream_mute = rt.preset.channels[ChannelId::Mic.index()].stream_mute;
        let in_devs: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].input_device.clone());
        let out_devs: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].output_device.clone());

        rt.preset = loaded;
        rt.preset.link_output_devices = link_outs;
        rt.preset.personal_output_device = personal_dev;
        rt.preset.stream_output_device = stream_dev;
        rt.preset.app_routes = existing_routes;
        rt.preset.app_trims = existing_trims;
        rt.preset.hidden_apps = existing_hidden;
        rt.preset.show_test_gen = show_test_gen;
        rt.preset.ducking = existing_ducking;
        rt.preset.virtual_dsp_mode = existing_virt_mode;
        rt.preset.native_virtual_speakers = existing_native_virt;
        rt.preset.channel_virtual_sinks = existing_virt_sinks;
        rt.preset.overlay_hotkey = existing_hotkey;
        rt.preset.extra_hotkeys = existing_extra_hotkeys;
        rt.preset.quick_output_a = existing_quick_a;
        rt.preset.quick_output_b = existing_quick_b;
        rt.preset.auto_route = existing_auto_route;
        rt.preset.auto_route_ignored = existing_auto_ignored;
        rt.preset.push_to = existing_push_to;
        rt.preset.osd = existing_osd;
        rt.preset.chimes = existing_chimes;
        rt.preset.mic_sidetone_gain = existing_sidetone;
        // Keep Mic hardware/stream mute synced with live mic instead of stale preset state
        rt.preset.channels[ChannelId::Mic.index()].stream_mute = existing_mic_stream_mute;
        for (i, d) in in_devs.into_iter().enumerate() {
            rt.preset.channels[i].input_device = d;
        }
        for (i, d) in out_devs.into_iter().enumerate() {
            rt.preset.channels[i].output_device = d;
        }
        rt.rebuild_routes_map();
        rt.mic_vol_dirty = true;
        rt.master_sync_dirty = true;
        let preset_copy = rt.preset.clone();
        rt.handle.push_preset(&preset_copy);
        save_last_session(&preset_copy);
        let next_mic_capture =
            !rt.preset.channels[ChannelId::Mic.index()].personal_mute || rt.preset.streamer_mode;
        (preset_copy, prev_mic_capture != next_mic_capture)
    };
    if needs_audio_rebuild {
        state.rebuild_audio();
    }
    Ok(preset_copy)
}

#[tauri::command]
fn apply_preset(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    name: String,
) -> Result<MixerPreset, String> {
    let preset_copy = apply_preset_by_name(&state, &name)?;
    play_chime_if_enabled(&state, ChimeKind::Profile);
    show_osd_toast(
        &app,
        &state,
        "Profile Loaded",
        &preset_copy.name,
        "#a78bfa",
        "profile",
        false,
    );
    emit_state_sync(&app, &preset_copy, Some(window.label()));
    refresh_tray_ui(&app, None);
    Ok(preset_copy)
}

#[tauri::command]
fn save_preset(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    name: String,
) -> Result<PresetSummary, String> {
    let (summary, snapshot) = {
        let mut rt = state.runtime.lock().unwrap();
        let mut candidate = rt.preset.clone();
        candidate.name = name;
        let summary = save_user_preset(candidate)?;
        rt.preset.name = summary.name.clone();
        save_last_session(&rt.preset);
        (summary, rt.preset.clone())
    };
    emit_state_sync(&app, &snapshot, Some(window.label()));
    refresh_tray_ui(&app, None);
    Ok(summary)
}

#[tauri::command]
fn delete_preset(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<MixerPreset, String> {
    delete_user_preset(&name)?;
    let snapshot = {
        let mut rt = state.runtime.lock().unwrap();
        if rt.preset.name.eq_ignore_ascii_case(&name) {
            rt.preset.name = "Studio Default".to_string();
            save_last_session(&rt.preset);
        }
        rt.preset.clone()
    };
    emit_state_sync(&app, &snapshot, None);
    refresh_tray_ui(&app, None);
    Ok(snapshot)
}

#[tauri::command]
fn set_app_hidden(
    state: State<'_, AppState>,
    process_name: String,
    hidden: bool,
) -> MixerPreset {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset
        .hidden_apps
        .retain(|h| !h.eq_ignore_ascii_case(&process_name));
    if hidden {
        rt.preset.hidden_apps.push(process_name);
    }
    let copy = rt.preset.clone();
    save_last_session(&copy);
    copy
}

fn discover_native_speaker_sinks() -> [Option<String>; 4] {
    let mut sinks: [Option<String>; 4] = [None, None, None, None];
    for ep in list_active_render_endpoints() {
        if let Some(ch_idx) = native_speaker_channel_index(&ep.display_name) {
            if sinks[ch_idx].is_none() {
                sinks[ch_idx] = Some(ep.display_name);
            }
        }
    }
    sinks
}

#[tauri::command]
fn open_usbip_download_page() -> Result<(), String> {
    open_usbip_releases_browser()
}

#[tauri::command]
fn launch_usbip_installer() -> Result<String, String> {
    launch_downloaded_usbip_installer()
}

#[tauri::command]
fn set_native_virtual_speakers(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<MixerPreset, String> {
    if enabled {
        let (_, outputs) = enumerate_devices();
        let first_physical = outputs
            .iter()
            .find(|d| !is_virtual_audio_device_name(&d.name))
            .map(|d| d.name.clone())
            .ok_or_else(|| "No physical playback output device found.".to_string())?;

        // Start AudioMix's embedded USB/IP v0x0111 UAC1 server and attach 1-1..1-4
        state.native_host.attach_all()?;

        // Poll briefly for Windows `usbaudio.sys` PnP enumeration of the 4 virtual speakers
        let mut discovered = [None, None, None, None];
        for _ in 0..15 {
            discovered = discover_native_speaker_sinks();
            if discovered.iter().all(|s| s.is_some()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(140));
        }

        let primary_sink = discovered.iter().flatten().next().cloned();
        let (updated, routes, targets, ch_outputs) = {
            let mut rt = state.runtime.lock().unwrap();
            let chosen_physical = rt
                .preset
                .personal_output_device
                .as_deref()
                .filter(|d| !is_virtual_audio_device_name(d))
                .map(|s| s.to_string())
                .unwrap_or(first_physical);

            rt.preset.personal_output_device = Some(chosen_physical.clone());
            for ch_idx in 0..4 {
                if rt.preset.channels[ch_idx]
                    .output_device
                    .as_deref()
                    .map(is_virtual_audio_device_name)
                    .unwrap_or(true)
                {
                    rt.preset.channels[ch_idx].output_device = Some(chosen_physical.clone());
                }
                if rt.preset.channels[ch_idx]
                    .input_device
                    .as_deref()
                    .map(is_virtual_audio_device_name)
                    .unwrap_or(false)
                {
                    rt.preset.channels[ch_idx].input_device = None;
                }
            }
            rt.preset.native_virtual_speakers = true;
            rt.preset.virtual_dsp_mode = true;
            rt.preset.channel_virtual_sinks = discovered;
            save_last_session(&rt.preset);
            (
                rt.preset.clone(),
                rt.routes.clone(),
                rt.compute_session_targets(),
                rt.channel_effective_outputs(),
            )
        };

        // Bind lock-free USB/IP -> RT MixerGraph producers first so incoming audio flows immediately
        state.rebuild_audio();

        if let Some(sink) = primary_sink.as_deref() {
            let _ = set_system_default_render_device(sink);
            state.runtime.lock().unwrap().master_sync_dirty = true;
        }
        // Keep physical microphone locked as Windows default capture endpoint
        if let Some(mic_dev) = updated.channels[ChannelId::Mic.index()]
            .input_device
            .as_deref()
            .filter(|d| !is_virtual_audio_device_name(d))
        {
            let _ = set_system_default_capture_device(mic_dev);
        }
        let sessions = enumerate_and_sync(&routes, Some(&targets));
        {
            let mut rt = state.runtime.lock().unwrap();
            rt.applied_pid_devices.clear();
            let rt_ref = &mut *rt;
            sync_windows_app_endpoints(
                &sessions,
                &ch_outputs,
                &mut rt_ref.applied_pid_devices,
                &mut rt_ref.pid_heal_times,
                true,
            );
        }
        let _ = app.emit("mixer://devices-changed", ());
        refresh_tray_ui(&app, None);
        Ok(updated)
    } else {
        let (_, outputs) = enumerate_devices();
        let (updated, physical_dev, routes, targets, ch_outputs) = {
            let mut rt = state.runtime.lock().unwrap();
            rt.preset.native_virtual_speakers = false;
            rt.preset.virtual_dsp_mode = false;
            rt.preset.channel_virtual_sinks = [None, None, None, None];
            let phys = rt
                .preset
                .personal_output_device
                .clone()
                .filter(|d| !is_virtual_audio_device_name(d))
                .or_else(|| {
                    outputs
                        .iter()
                        .find(|d| !is_virtual_audio_device_name(&d.name))
                        .map(|d| d.name.clone())
                });
            save_last_session(&rt.preset);
            (
                rt.preset.clone(),
                phys,
                rt.routes.clone(),
                rt.compute_session_targets(),
                rt.channel_effective_outputs(),
            )
        };

        if let Some(dev) = physical_dev.as_deref() {
            let _ = set_system_default_render_device(dev);
        }
        state.native_host.detach_all();
        state.native_host.clear_all_producers();
        state.native_host.stop_server();

        let sessions = enumerate_and_sync(&routes, Some(&targets));
        {
            let mut rt = state.runtime.lock().unwrap();
            rt.applied_pid_devices.clear();
            let rt_ref = &mut *rt;
            sync_windows_app_endpoints(
                &sessions,
                &ch_outputs,
                &mut rt_ref.applied_pid_devices,
                &mut rt_ref.pid_heal_times,
                true,
            );
        }
        state.rebuild_audio();
        let _ = app.emit("mixer://devices-changed", ());
        refresh_tray_ui(&app, None);
        Ok(updated)
    }
}

#[tauri::command]
fn set_virtual_dsp_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<MixerPreset, String> {
    let (inputs, outputs) = enumerate_devices();
    let out_names: Vec<String> = outputs.iter().map(|d| d.name.clone()).collect();
    let in_names: Vec<String> = inputs.iter().map(|d| d.name.clone()).collect();
    let pairs = match_virtual_cable_pairs(&out_names, &in_names);

    if enabled {
        if pairs.is_empty() {
            return Err(
                "No external virtual audio cables detected. Use AudioMix Native Virtual Speakers above, or install VB-Cable and click Refresh."
                    .to_string(),
            );
        }

        // Guarantee physical Personal Master Output is a real speaker/headset (never a virtual cable!)
        let first_physical = outputs
            .iter()
            .find(|d| !is_virtual_audio_device_name(&d.name))
            .map(|d| d.name.clone())
            .ok_or_else(|| "No physical playback output device found.".to_string())?;

        // Only detach Native Virtual Speakers AFTER verifying external cables & physical output exist!
        let was_native = state.runtime.lock().unwrap().preset.native_virtual_speakers;
        if was_native {
            state.native_host.detach_all();
            state.native_host.clear_all_producers();
            state.native_host.stop_server();
        }

        let primary_sink = pairs[0].render_name.clone();
        let (updated, routes, targets, ch_outputs) = {
            let mut rt = state.runtime.lock().unwrap();
            let chosen_physical = rt
                .preset
                .personal_output_device
                .as_deref()
                .filter(|d| !is_virtual_audio_device_name(d))
                .map(|s| s.to_string())
                .unwrap_or(first_physical);

            rt.preset.personal_output_device = Some(chosen_physical.clone());
            for ch_idx in 0..4 {
                if rt.preset.channels[ch_idx]
                    .output_device
                    .as_deref()
                    .map(is_virtual_audio_device_name)
                    .unwrap_or(true)
                {
                    rt.preset.channels[ch_idx].output_device = Some(chosen_physical.clone());
                }
                rt.preset.channels[ch_idx].input_device = None;
                rt.preset.channel_virtual_sinks[ch_idx] = None;
            }

            if pairs.len() == 1 {
                // Single-Cable Shared Live DSP Mode: all Windows apps feed pairs[0] -> processed live by GAME DSP strip
                rt.preset.channels[0].input_device = Some(pairs[0].capture_name.clone());
                rt.preset.channel_virtual_sinks[0] = Some(pairs[0].render_name.clone());
            } else {
                // Multi-Cable Sonar Mode: map each available cable to Game / Chat / Media / Aux
                for (i, pair) in pairs.iter().take(4).enumerate() {
                    rt.preset.channels[i].input_device = Some(pair.capture_name.clone());
                    rt.preset.channel_virtual_sinks[i] = Some(pair.render_name.clone());
                }
            }

            rt.preset.native_virtual_speakers = false;
            rt.preset.virtual_dsp_mode = true;
            save_last_session(&rt.preset);
            (
                rt.preset.clone(),
                rt.routes.clone(),
                rt.compute_session_targets(),
                rt.channel_effective_outputs(),
            )
        };

        // Route Windows default output to primary virtual cable sink & pin routed apps to their channel sinks
        let _ = set_system_default_render_device(&primary_sink);
        // Keep Windows' default microphone on the user's physical mic (so Virtual Cables never hijack Discord/Game mics!)
        if let Some(mic_dev) = updated.channels[ChannelId::Mic.index()]
            .input_device
            .as_deref()
            .filter(|d| !is_virtual_audio_device_name(d))
        {
            let _ = set_system_default_capture_device(mic_dev);
        }
        let sessions = enumerate_and_sync(&routes, Some(&targets));
        {
            let mut rt = state.runtime.lock().unwrap();
            rt.applied_pid_devices.clear();
            let rt_ref = &mut *rt;
            sync_windows_app_endpoints(
                &sessions,
                &ch_outputs,
                &mut rt_ref.applied_pid_devices,
                &mut rt_ref.pid_heal_times,
                true,
            );
        }
        state.rebuild_audio();
        let _ = app.emit("mixer://devices-changed", ());
        refresh_tray_ui(&app, None);
        Ok(updated)
    } else {
        let (updated, physical_dev, routes, targets, ch_outputs) = {
            let mut rt = state.runtime.lock().unwrap();
            rt.preset.native_virtual_speakers = false;
            rt.preset.virtual_dsp_mode = false;
            rt.preset.channel_virtual_sinks = [None, None, None, None];
            for ch_idx in 0..4 {
                if rt.preset.channels[ch_idx]
                    .input_device
                    .as_deref()
                    .map(is_virtual_audio_device_name)
                    .unwrap_or(false)
                {
                    rt.preset.channels[ch_idx].input_device = None;
                }
            }
            let phys = rt
                .preset
                .personal_output_device
                .clone()
                .filter(|d| !is_virtual_audio_device_name(d))
                .or_else(|| {
                    outputs
                        .iter()
                        .find(|d| !is_virtual_audio_device_name(&d.name))
                        .map(|d| d.name.clone())
                });
            save_last_session(&rt.preset);
            (
                rt.preset.clone(),
                phys,
                rt.routes.clone(),
                rt.compute_session_targets(),
                rt.channel_effective_outputs(),
            )
        };

        if let Some(dev) = physical_dev.as_deref() {
            let _ = set_system_default_render_device(dev);
        }
        let sessions = enumerate_and_sync(&routes, Some(&targets));
        {
            let mut rt = state.runtime.lock().unwrap();
            rt.applied_pid_devices.clear();
            let rt_ref = &mut *rt;
            sync_windows_app_endpoints(
                &sessions,
                &ch_outputs,
                &mut rt_ref.applied_pid_devices,
                &mut rt_ref.pid_heal_times,
                true,
            );
        }
        state.rebuild_audio();
        let _ = app.emit("mixer://devices-changed", ());
        refresh_tray_ui(&app, None);
        Ok(updated)
    }
}

#[tauri::command]
fn set_show_test_gen(state: State<'_, AppState>, show: bool) -> MixerPreset {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.show_test_gen = show;
    let copy = rt.preset.clone();
    save_last_session(&copy);
    copy
}

const PINNED_WIDGET_W: f64 = 500.0;
const PINNED_WIDGET_H: f64 = 480.0;

#[derive(Debug, Clone, serde::Serialize)]
struct MasterSyncPayload {
    fader: f32,
    mute: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
struct MiniModePayload {
    enabled: bool,
    pinned: bool,
}

/// Return `(x, y, width, height)` in physical pixels of the monitor currently containing the cursor.
#[cfg(windows)]
fn active_monitor_rect() -> Option<(i32, i32, u32, u32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: core::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r = info.rcMonitor;
            let w = (r.right - r.left).max(640) as u32;
            let h = (r.bottom - r.top).max(480) as u32;
            return Some((r.left, r.top, w, h));
        }
    }
    None
}

#[cfg(not(windows))]
fn active_monitor_rect() -> Option<(i32, i32, u32, u32)> {
    None
}

/// Apply native Windows Game Bar HUD window flags to the dedicated per-pixel-transparent
/// `"overlay"` window (`WS_EX_TOOLWINDOW`, no taskbar/Alt+Tab clutter, `HWND_TOPMOST`).
/// Note: deliberately does NOT set `WS_EX_LAYERED` so DirectComposition per-pixel alpha
/// keeps text, sliders, and VU meters 100% sharp over semi-transparent frosted glass!
fn apply_overlay_native_style(win: &tauri::WebviewWindow, promote_topmost: bool) {
    let _ = win.set_decorations(false);
    let _ = win.set_skip_taskbar(true);
    let _ = win.set_shadow(false);
    let _ = win.set_always_on_top(true);

    #[cfg(windows)]
    if let Ok(hwnd_raw) = win.hwnd() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
            SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WS_EX_APPWINDOW,
            WS_EX_TOOLWINDOW,
        };
        unsafe {
            let hwnd = HWND(hwnd_raw.0);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let desired = (ex | (WS_EX_TOOLWINDOW.0 as isize)) & !(WS_EX_APPWINDOW.0 as isize);
            if desired != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
            }
            if promote_topmost {
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
            }
        }
    }
}

fn layout_overlay_bounds(win: &tauri::WebviewWindow, pinned: bool) {
    if pinned {
        // Compact floating translucent widget (stays over game while playing)
        let _ = win.set_size(tauri::LogicalSize::new(PINNED_WIDGET_W, PINNED_WIDGET_H));
        if let Some((mx, my, mw, _mh)) = active_monitor_rect() {
            let scale = win.scale_factor().unwrap_or(1.0);
            let pw = (PINNED_WIDGET_W * scale) as i32;
            let margin = (24.0 * scale) as i32;
            let px = mx + (mw as i32 - pw - margin).max(margin);
            let py = my + margin;
            let _ = win.set_position(PhysicalPosition::new(px, py));
        } else {
            let _ = win.center();
        }
    } else if let Some((mx, my, mw, mh)) = active_monitor_rect() {
        // Full-monitor transparent Game Bar HUD scrim over active game monitor
        let _ = win.set_position(PhysicalPosition::new(mx, my));
        let _ = win.set_size(PhysicalSize::new(mw, mh));
    } else {
        let _ = win.set_size(tauri::LogicalSize::new(1280.0, 720.0));
        let _ = win.center();
    }
}

fn ensure_overlay_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    if let Some(existing) = app.get_webview_window("overlay") {
        return Ok(existing);
    }
    let overlay = WebviewWindowBuilder::new(
        app,
        "overlay",
        WebviewUrl::App("index.html?view=overlay".into()),
    )
    .title("AudioMix HUD")
    .inner_size(PINNED_WIDGET_W, PINNED_WIDGET_H)
    .transparent(true)
    .decorations(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .shadow(false)
    .resizable(false)
    .visible(false)
    .build()
    .map_err(|e| format!("Failed to create HUD overlay window: {e}"))?;
    apply_overlay_native_style(&overlay, false);
    Ok(overlay)
}

fn show_overlay_window(app: &AppHandle, state: &AppState, pinned: bool) -> Result<(), String> {
    let overlay = ensure_overlay_window(app)?;
    {
        let mut rt = state.runtime.lock().unwrap();
        rt.mini_pinned = pinned;
        rt.overlay_opened_at = Instant::now();
        rt.sessions_dirty = true;
    }
    layout_overlay_bounds(&overlay, pinned);
    let _ = overlay.emit(
        "mixer://mini-mode",
        MiniModePayload {
            enabled: true,
            pinned,
        },
    );
    let _ = overlay.unminimize();
    let _ = overlay.show();
    apply_overlay_native_style(&overlay, true);
    let _ = overlay.set_focus();
    Ok(())
}

/// Toggle the dedicated per-pixel-transparent Game Bar HUD from the global Windows hotkey.
/// Never touches or shrinks the main console window.
fn toggle_quick_overlay(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(state) = handle.try_state::<AppState>() else {
            return;
        };
        let Ok(overlay) = ensure_overlay_window(&handle) else {
            return;
        };
        let visible =
            overlay.is_visible().unwrap_or(false) && !overlay.is_minimized().unwrap_or(false);

        if visible {
            let _ = overlay.hide();
        } else {
            // Game Bar HUD mode: full-monitor translucent scrim + floating frosted widgets
            let _ = show_overlay_window(&handle, &state, false);
        }
    });
}

#[tauri::command]
fn set_mini_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
    always_on_top: Option<bool>,
) -> Result<(), String> {
    if enabled {
        if let Some(main_win) = app.get_webview_window("main") {
            capture_and_save_window_geometry(&main_win.as_ref().window());
            let _ = main_win.hide();
        }
        show_overlay_window(&app, &state, always_on_top.unwrap_or(true))
    } else {
        if let Some(overlay) = app.get_webview_window("overlay") {
            let _ = overlay.hide();
        }
        show_main_window(&app);
        Ok(())
    }
}

#[tauri::command]
fn dismiss_mini_overlay(app: AppHandle) -> Result<(), String> {
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.hide();
    }
    Ok(())
}

const OSD_W: f64 = 248.0;
const OSD_H: f64 = 54.0;

#[derive(Clone, serde::Serialize)]
struct OsdToastPayload {
    title: String,
    subtitle: String,
    accent: String,
    icon: String,
    duration_ms: u32,
    position: OsdPosition,
    seq: u64,
}

fn play_chime_if_enabled(state: &AppState, kind: ChimeKind) {
    let mut rt = state.runtime.lock().unwrap();
    let cfg = rt.preset.chimes;
    if !cfg.enabled || cfg.volume <= 0.005 {
        return;
    }
    let allowed = match kind {
        ChimeKind::MuteOn | ChimeKind::MuteOff => cfg.on_mic_mute,
        ChimeKind::Switch => cfg.on_output_switch,
        ChimeKind::Profile => cfg.on_profile_change,
        ChimeKind::Tick => cfg.on_output_switch || cfg.on_mic_mute,
    };
    if allowed {
        rt.handle.send(EngineCommand::PlayChime {
            kind,
            volume: cfg.volume.clamp(0.0, 1.0),
        });
    }
}

fn apply_osd_native_style(win: &tauri::WebviewWindow, show_no_activate: bool) {
    let _ = win.set_decorations(false);
    let _ = win.set_skip_taskbar(true);
    let _ = win.set_shadow(false);
    let _ = win.set_always_on_top(true);
    let _ = win.set_ignore_cursor_events(true);

    #[cfg(windows)]
    if let Ok(hwnd_raw) = win.hwnd() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
            HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        };
        unsafe {
            let hwnd = HWND(hwnd_raw.0);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let desired = (ex
                | (WS_EX_TOOLWINDOW.0 as isize)
                | (WS_EX_NOACTIVATE.0 as isize)
                | (WS_EX_TRANSPARENT.0 as isize))
                & !(WS_EX_APPWINDOW.0 as isize);
            if desired != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
            }
            if show_no_activate {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
            }
        }
    }
}

fn ensure_osd_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    if let Some(existing) = app.get_webview_window("osd") {
        return Ok(existing);
    }
    let osd = WebviewWindowBuilder::new(app, "osd", WebviewUrl::App("index.html?view=osd".into()))
        .title("AudioMix OSD")
        .inner_size(OSD_W, OSD_H)
        .transparent(true)
        .decorations(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .shadow(false)
        .resizable(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| format!("Failed to create OSD window: {e}"))?;
    apply_osd_native_style(&osd, false);
    Ok(osd)
}

fn foreground_or_cursor_monitor_rect() -> Option<(i32, i32, u32, u32)> {
    #[cfg(windows)]
    {
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        unsafe {
            let fg = GetForegroundWindow();
            if !fg.0.is_null() {
                let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO {
                    cbSize: core::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut info).as_bool() {
                    let r = info.rcMonitor;
                    let w = (r.right - r.left).max(640) as u32;
                    let h = (r.bottom - r.top).max(480) as u32;
                    return Some((r.left, r.top, w, h));
                }
            }
        }
    }
    active_monitor_rect()
}

fn layout_osd_bounds(win: &tauri::WebviewWindow, pos: OsdPosition) {
    let _ = win.set_size(tauri::LogicalSize::new(OSD_W, OSD_H));
    if let Some((mx, my, mw, mh)) = foreground_or_cursor_monitor_rect() {
        let scale = win.scale_factor().unwrap_or(1.0);
        let pw = (OSD_W * scale).round() as i32;
        let ph = (OSD_H * scale).round() as i32;
        let margin = (16.0 * scale).round() as i32;
        let bottom_margin = (56.0 * scale).round() as i32; // Clear Windows taskbar
        let (px, py) = match pos {
            OsdPosition::TopRight => (mx + (mw as i32 - pw - margin).max(margin), my + margin),
            OsdPosition::TopLeft => (mx + margin, my + margin),
            OsdPosition::TopCenter => (mx + ((mw as i32 - pw) / 2).max(margin), my + margin),
            OsdPosition::BottomRight => (
                mx + (mw as i32 - pw - margin).max(margin),
                my + (mh as i32 - ph - bottom_margin).max(margin),
            ),
            OsdPosition::BottomLeft => (
                mx + margin,
                my + (mh as i32 - ph - bottom_margin).max(margin),
            ),
        };
        let _ = win.set_position(PhysicalPosition::new(px, py));
    }
}

fn show_osd_toast(
    app: &AppHandle,
    state: &AppState,
    title: &str,
    subtitle: &str,
    accent: &str,
    icon: &str,
    force: bool,
) {
    let cfg = {
        let rt = state.runtime.lock().unwrap();
        rt.preset.osd
    };
    if !cfg.enabled && !force {
        return;
    }

    let seq = state.osd_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let payload = OsdToastPayload {
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        accent: accent.to_string(),
        icon: icon.to_string(),
        duration_ms: cfg.duration_ms.clamp(800, 4000),
        position: cfg.position,
        seq,
    };

    let app_h = app.clone();
    let seq_arc = Arc::clone(&state.osd_seq);
    let pos = cfg.position;
    let hide_after_ms = payload.duration_ms as u64 + 340;

    let _ = app.run_on_main_thread(move || {
        let Ok(win) = ensure_osd_window(&app_h) else {
            return;
        };
        // Apply WS_EX_NOACTIVATE + WS_EX_TOOLWINDOW + click-through BEFORE win.show()
        // so WebView2 marks its compositor visible (`put_IsVisible(TRUE)`) without stealing game focus.
        apply_osd_native_style(&win, false);
        layout_osd_bounds(&win, pos);
        let _ = win.show();
        apply_osd_native_style(&win, true);
        let _ = win.emit("mixer://osd-toast", payload);

        let hide_app = app_h.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(hide_after_ms));
            if seq_arc.load(Ordering::SeqCst) == seq {
                let h = hide_app.clone();
                let _ = hide_app.run_on_main_thread(move || {
                    if let Some(w) = h.get_webview_window("osd") {
                        let _ = w.hide();
                    }
                });
            }
        });
    });
}

#[tauri::command]
fn start_overlay_drag(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("overlay")
        .or_else(|| app.get_webview_window("main"))
        .ok_or_else(|| "Overlay window unavailable".to_string())?;
    win.start_dragging()
        .map_err(|e| format!("Failed to start drag: {e}"))
}

#[tauri::command]
fn window_start_drag(window: tauri::WebviewWindow) -> Result<(), String> {
    window
        .start_dragging()
        .map_err(|e| format!("Failed to start drag: {e}"))
}

#[tauri::command]
fn window_minimize(window: tauri::WebviewWindow) {
    let _ = window.minimize();
}

#[tauri::command]
fn window_toggle_maximize(window: tauri::WebviewWindow) -> bool {
    let is_max = window.is_maximized().unwrap_or(false);
    if is_max {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
    let next = window.is_maximized().unwrap_or(!is_max);
    let _ = window.emit("mixer://window-maximized", next);
    next
}

#[tauri::command]
fn window_is_maximized(window: tauri::WebviewWindow) -> bool {
    window.is_maximized().unwrap_or(false)
}

#[tauri::command]
fn window_close(window: tauri::WebviewWindow) {
    if window.label() == "main" {
        if let Ok(pos) = window.outer_position() {
            if let Ok(size) = window.inner_size() {
                let maximized = window.is_maximized().unwrap_or(false);
                if maximized {
                    if let Some(mut prev) = load_window_geometry() {
                        prev.maximized = true;
                        save_window_geometry(prev);
                    }
                } else {
                    save_window_geometry(WindowGeometry {
                        x: pos.x,
                        y: pos.y,
                        width: size.width,
                        height: size.height,
                        maximized,
                    });
                }
            }
        }
    }
    let _ = window.hide();
}

fn collect_all_hotkeys(preset: &MixerPreset) -> HashMap<HotkeyAction, String> {
    let mut map = HashMap::new();
    map.insert(HotkeyAction::Overlay, preset.overlay_hotkey.clone());
    map.insert(HotkeyAction::MicMute, preset.extra_hotkeys.mic_mute.clone());
    map.insert(
        HotkeyAction::MasterMute,
        preset.extra_hotkeys.master_mute.clone(),
    );
    map.insert(
        HotkeyAction::ChatMixGame,
        preset.extra_hotkeys.chatmix_game.clone(),
    );
    map.insert(
        HotkeyAction::ChatMixChat,
        preset.extra_hotkeys.chatmix_chat.clone(),
    );
    map.insert(
        HotkeyAction::OutputSwitch,
        preset.extra_hotkeys.output_switch.clone(),
    );
    map
}

fn switch_personal_output_device(
    app: &AppHandle,
    state: &AppState,
    dev_name: String,
) -> Result<MixerPreset, String> {
    let is_virt = {
        let rt = state.runtime.lock().unwrap();
        if (rt.preset.virtual_dsp_mode || rt.preset.native_virtual_speakers)
            && is_virtual_audio_device_name(&dev_name)
        {
            return Err(
                "Cannot switch physical output to a virtual audio device while Virtual DSP Mode is active."
                    .to_string(),
            );
        }
        for ch in &rt.preset.channels {
            if would_create_feedback_loop(ch.input_device.as_deref(), &[Some(dev_name.as_str())]) {
                return Err(format!(
                    "Blocked routing: output device would create a feedback loop with {} channel input.",
                    ch.id.label()
                ));
            }
        }
        rt.preset.virtual_dsp_mode || rt.preset.native_virtual_speakers
    };
    if !is_virt {
        set_system_default_render_device(&dev_name)?;
    }
    let (updated, routes, targets, ch_outputs) = {
        let mut rt = state.runtime.lock().unwrap();
        rt.preset.link_output_devices = true;
        rt.preset.personal_output_device = Some(dev_name.clone());
        for ch_id in [
            ChannelId::Game,
            ChannelId::Chat,
            ChannelId::Media,
            ChannelId::Aux,
        ] {
            rt.preset.channels[ch_id.index()].output_device = Some(dev_name.clone());
        }
        save_last_session(&rt.preset);
        (
            rt.preset.clone(),
            rt.routes.clone(),
            rt.compute_session_targets(),
            rt.channel_effective_outputs(),
        )
    };
    let sessions = enumerate_and_sync(&routes, Some(&targets));
    {
        let mut rt = state.runtime.lock().unwrap();
        let rt_ref = &mut *rt;
        sync_windows_app_endpoints(
            &sessions,
            &ch_outputs,
            &mut rt_ref.applied_pid_devices,
            &mut rt_ref.pid_heal_times,
            true,
        );
    }
    state.rebuild_audio();
    let _ = app.emit("mixer://devices-changed", ());
    refresh_tray_ui(app, None);
    Ok(updated)
}

fn perform_quick_output_toggle(app: &AppHandle, state: &AppState) -> Result<MixerPreset, String> {
    let (_, outputs) = enumerate_devices();
    let physical: Vec<String> = outputs
        .into_iter()
        .filter(|d| !is_virtual_audio_device_name(&d.name))
        .map(|d| d.name)
        .collect();

    let (target_dev, persist_pair) = {
        let rt = state.runtime.lock().unwrap();
        let cur = rt.preset.personal_output_device.clone();
        let mut a = rt
            .preset
            .quick_output_a
            .clone()
            .filter(|s| !s.trim().is_empty());
        let mut b = rt
            .preset
            .quick_output_b
            .clone()
            .filter(|s| !s.trim().is_empty());
        let mut should_persist = false;

        // If user hasn't picked Output A/B yet, auto-seed from the first 2 physical outputs
        if a.is_none() || b.is_none() {
            if physical.len() < 2 {
                return Err(
                    "Need at least two physical playback outputs (e.g. Headphones and Speakers) to toggle."
                        .to_string(),
                );
            }
            if a.is_none() {
                a = cur
                    .clone()
                    .filter(|c| physical.iter().any(|p| p.eq_ignore_ascii_case(c)))
                    .or_else(|| physical.first().cloned());
                should_persist = true;
            }
            if b.is_none() {
                b = physical
                    .iter()
                    .find(|p| {
                        a.as_deref()
                            .map(|an| !p.eq_ignore_ascii_case(an))
                            .unwrap_or(true)
                    })
                    .cloned();
                should_persist = true;
            }
        }

        let (Some(out_a), Some(out_b)) = (a.clone(), b.clone()) else {
            return Err("Configure Output A and Output B in Settings → Audio Devices.".to_string());
        };
        let is_on_a = cur
            .as_deref()
            .map(|c| c.eq_ignore_ascii_case(&out_a))
            .unwrap_or(false);
        let next = if is_on_a { out_b } else { out_a };
        (
            next,
            if should_persist {
                Some((a, b))
            } else {
                None
            },
        )
    };

    if let Some((a, b)) = persist_pair {
        let mut rt = state.runtime.lock().unwrap();
        rt.preset.quick_output_a = a;
        rt.preset.quick_output_b = b;
        save_last_session(&rt.preset);
    }

    let res = switch_personal_output_device(app, state, target_dev.clone());
    if res.is_ok() {
        play_chime_if_enabled(state, ChimeKind::Switch);
        show_osd_toast(
            app,
            state,
            "Output Switched",
            &target_dev,
            "#34d399",
            "output",
            false,
        );
    }
    res
}

#[tauri::command]
fn set_quick_outputs(
    state: State<'_, AppState>,
    output_a: Option<String>,
    output_b: Option<String>,
) -> MixerPreset {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.quick_output_a = output_a.filter(|s| !s.trim().is_empty());
    rt.preset.quick_output_b = output_b.filter(|s| !s.trim().is_empty());
    let copy = rt.preset.clone();
    save_last_session(&copy);
    copy
}

#[tauri::command]
fn toggle_quick_output(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<MixerPreset, String> {
    perform_quick_output_toggle(&app, &state)
}

#[tauri::command]
fn set_overlay_hotkey(
    state: State<'_, AppState>,
    hotkey: String,
) -> Result<MixerPreset, String> {
    let normalized = hotkey.trim().to_string();
    {
        let guard = state.hotkey_mgr.lock().unwrap();
        if let Some(mgr) = guard.as_ref() {
            mgr.update_action(HotkeyAction::Overlay, &normalized)?;
        }
    }
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.overlay_hotkey = normalized;
    let copy = rt.preset.clone();
    save_last_session(&copy);
    Ok(copy)
}

#[tauri::command]
fn set_extra_hotkey(
    state: State<'_, AppState>,
    action: HotkeyAction,
    hotkey: String,
) -> Result<MixerPreset, String> {
    let normalized = hotkey.trim().to_string();
    {
        let guard = state.hotkey_mgr.lock().unwrap();
        if let Some(mgr) = guard.as_ref() {
            mgr.update_action(action, &normalized)?;
        }
    }
    let mut rt = state.runtime.lock().unwrap();
    match action {
        HotkeyAction::Overlay => rt.preset.overlay_hotkey = normalized,
        HotkeyAction::MicMute => rt.preset.extra_hotkeys.mic_mute = normalized,
        HotkeyAction::MasterMute => rt.preset.extra_hotkeys.master_mute = normalized,
        HotkeyAction::ChatMixGame => rt.preset.extra_hotkeys.chatmix_game = normalized,
        HotkeyAction::ChatMixChat => rt.preset.extra_hotkeys.chatmix_chat = normalized,
        HotkeyAction::OutputSwitch => rt.preset.extra_hotkeys.output_switch = normalized,
    }
    let copy = rt.preset.clone();
    save_last_session(&copy);
    Ok(copy)
}

#[tauri::command]
fn set_hotkey_recording(state: State<'_, AppState>, active: bool) {
    if let Ok(guard) = state.hotkey_mgr.lock() {
        if let Some(mgr) = guard.as_ref() {
            mgr.set_paused(active);
        }
    }
}

#[tauri::command]
fn poll_hotkey_capture(allow_single_key_and_mouse: bool) -> Option<String> {
    poll_pressed_hotkey(allow_single_key_and_mouse)
}

fn apply_mic_hardware_mute_state(app: &AppHandle, state: &AppState, muted: bool) {
    let _mute_guard = state.mic_mute_lock.lock().unwrap();
    let mic_dev = {
        let rt = state.runtime.lock().unwrap();
        rt.preset.channels[ChannelId::Mic.index()]
            .input_device
            .clone()
    };
    if let Ok(updated) = set_hardware_mic_mute(mic_dev.as_deref(), muted) {
        let muted_flag = updated.muted;
        state
            .last_synced_mic_muted
            .store(if muted_flag { 2 } else { 1 }, Ordering::Release);
        {
            let mut rt = state.runtime.lock().unwrap();
            rt.preset.channels[ChannelId::Mic.index()].stream_mute = muted_flag;
            rt.handle.send(EngineCommand::SetBusMute {
                ch: ChannelId::Mic,
                bus: BusId::Stream,
                muted: muted_flag,
            });
        }
        let _ = app.emit("mixer://mic-hw-status", updated);
        refresh_tray_ui(app, Some(muted_flag));
    }
}

#[tauri::command]
fn set_push_to(
    app: AppHandle,
    state: State<'_, AppState>,
    config: PushToConfig,
) -> Result<MixerPreset, String> {
    let normalized = PushToConfig {
        mode: config.mode,
        key: config.key.trim().to_string(),
        release_delay_ms: config.release_delay_ms.min(1000),
    };
    let vks = parse_push_to_vks(&normalized.key)?;
    {
        let guard = state.push_to_mgr.lock().unwrap();
        if let Some(mgr) = guard.as_ref() {
            mgr.update(&normalized)?;
        }
    }
    let (prev_armed_ptt, next_armed_ptt, copy) = {
        let mut rt = state.runtime.lock().unwrap();
        let prev_ptt = rt.preset.push_to.mode == PushToMode::PushToTalk
            && !parse_push_to_vks(&rt.preset.push_to.key)
                .unwrap_or_default()
                .is_empty();
        let next_ptt = normalized.mode == PushToMode::PushToTalk && !vks.is_empty();
        rt.preset.push_to = normalized;
        let copy = rt.preset.clone();
        save_last_session(&copy);
        (prev_ptt, next_ptt, copy)
    };

    if !prev_armed_ptt && next_armed_ptt {
        // Arming Push-to-Talk starts with the mic muted until the user holds the talk key
        apply_mic_hardware_mute_state(&app, &state, true);
    } else if prev_armed_ptt && !next_armed_ptt {
        // Leaving Push-to-Talk restores an open mic so the user isn't stranded muted
        apply_mic_hardware_mute_state(&app, &state, false);
    }

    Ok(copy)
}

#[tauri::command]
fn set_always_on_top(
    app: AppHandle,
    state: State<'_, AppState>,
    pinned: bool,
) -> Result<(), String> {
    {
        let mut rt = state.runtime.lock().unwrap();
        rt.mini_pinned = pinned;
        rt.overlay_opened_at = Instant::now();
    }
    if let Some(overlay) = app.get_webview_window("overlay") {
        layout_overlay_bounds(&overlay, pinned);
        apply_overlay_native_style(&overlay, true);
    }
    Ok(())
}

#[tauri::command]
fn export_full_backup(
    state: State<'_, AppState>,
    frontend_prefs: serde_json::Value,
) -> Result<String, String> {
    let active_session = state.runtime.lock().unwrap().preset.clone();
    let bundle = FullBackupBundle {
        backup_schema_version: 1,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        active_session,
        user_presets: load_all_user_presets(),
        window_geometry: load_window_geometry(),
        frontend_prefs,
    };
    serde_json::to_string_pretty(&bundle)
        .map_err(|e| format!("Failed to serialize backup bundle: {e}"))
}

#[tauri::command]
fn import_full_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    json: String,
) -> Result<FullBackupImportResult, String> {
    let bundle: FullBackupBundle = serde_json::from_str(&json)
        .map_err(|e| format!("Invalid AudioMix backup file: {e}"))?;

    let restored_presets_count = restore_user_presets(&bundle.user_presets);
    if let Some(g) = bundle.window_geometry {
        save_window_geometry(g);
    }

    let (avail_in, avail_out) = enumerate_devices();
    let has_out = |name: &str| avail_out.iter().any(|d| d.name.eq_ignore_ascii_case(name));
    let has_in = |name: &str| avail_in.iter().any(|d| d.name.eq_ignore_ascii_case(name));

    let (preset_copy, prev_armed_ptt, next_armed_ptt) = {
        let mut rt = state.runtime.lock().unwrap();
        let prev_ptt = rt.preset.push_to.mode == PushToMode::PushToTalk
            && !parse_push_to_vks(&rt.preset.push_to.key)
                .unwrap_or_default()
                .is_empty();
        let prev_personal = rt.preset.personal_output_device.clone();
        let prev_stream = rt.preset.stream_output_device.clone();
        let prev_virt_mode = rt.preset.virtual_dsp_mode;
        let prev_native_virt = rt.preset.native_virtual_speakers;
        let prev_virt_sinks = rt.preset.channel_virtual_sinks.clone();
        let prev_in: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].input_device.clone());
        let prev_out: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].output_device.clone());

        let mut next = bundle.active_session;
        // Preserve active local virtual-speaker / virtual-cable topology so importing a backup
        // never strands Windows default audio on a detached virtual speaker.
        next.virtual_dsp_mode = prev_virt_mode;
        next.native_virtual_speakers = prev_native_virt;
        next.channel_virtual_sinks = prev_virt_sinks;
        if let Some(ref d) = next.personal_output_device {
            if !has_out(d) || ((prev_virt_mode || prev_native_virt) && is_virtual_audio_device_name(d)) {
                next.personal_output_device = prev_personal;
            }
        }
        if let Some(ref d) = next.stream_output_device {
            if !has_out(d) {
                next.stream_output_device = prev_stream;
            }
        }
        for i in 0..NUM_CHANNELS {
            if i < 4 && (prev_virt_mode || prev_native_virt) {
                next.channels[i].input_device = prev_in[i].clone();
            } else if let Some(ref d) = next.channels[i].input_device {
                if !has_in(d) {
                    next.channels[i].input_device = prev_in[i].clone();
                }
            }
            if let Some(ref d) = next.channels[i].output_device {
                if !has_out(d) || ((prev_virt_mode || prev_native_virt) && is_virtual_audio_device_name(d)) {
                    next.channels[i].output_device = prev_out[i].clone();
                }
            }
        }

        rt.preset = next;
        rt.duck_media_gain = 1.0;
        rt.duck_game_gain = 1.0;
        rt.rebuild_routes_map();
        rt.mic_vol_dirty = true;
        rt.master_sync_dirty = true;
        let copy = rt.preset.clone();
        let next_ptt = copy.push_to.mode == PushToMode::PushToTalk
            && !parse_push_to_vks(&copy.push_to.key)
                .unwrap_or_default()
                .is_empty();
        rt.handle.push_preset(&copy);
        save_last_session(&copy);
        (copy, prev_ptt, next_ptt)
    };

    if let Ok(guard) = state.hotkey_mgr.lock() {
        if let Some(mgr) = guard.as_ref() {
            for (action, spec) in collect_all_hotkeys(&preset_copy) {
                let _ = mgr.update_action(action, &spec);
            }
        }
    }
    if let Ok(guard) = state.push_to_mgr.lock() {
        if let Some(mgr) = guard.as_ref() {
            let _ = mgr.update(&preset_copy.push_to);
        }
    }
    if !prev_armed_ptt && next_armed_ptt {
        apply_mic_hardware_mute_state(&app, &state, true);
    } else if prev_armed_ptt && !next_armed_ptt {
        apply_mic_hardware_mute_state(&app, &state, false);
    }

    state.rebuild_audio();
    emit_state_sync(&app, &preset_copy, None);
    refresh_tray_ui(&app, None);
    let _ = app.emit("mixer://devices-changed", ());

    Ok(FullBackupImportResult {
        preset: preset_copy,
        restored_presets_count,
        frontend_prefs: bundle.frontend_prefs,
    })
}

#[tauri::command]
fn export_preset_json(state: State<'_, AppState>) -> Result<String, String> {
    let rt = state.runtime.lock().unwrap();
    serde_json::to_string_pretty(&rt.preset).map_err(|e| format!("Export failed: {e}"))
}

#[tauri::command]
fn import_preset_json(state: State<'_, AppState>, json: String) -> Result<MixerPreset, String> {
    let parsed: MixerPreset =
        serde_json::from_str(&json).map_err(|e| format!("Invalid preset JSON: {e}"))?;
    let (preset_copy, needs_audio_rebuild) = {
        let mut rt = state.runtime.lock().unwrap();
        // Preserve local hardware device bindings (and existing app routes if imported JSON has none)
        let prev_mic_capture =
            !rt.preset.channels[ChannelId::Mic.index()].personal_mute || rt.preset.streamer_mode;
        let link_outs = rt.preset.link_output_devices;
        let personal_dev = rt.preset.personal_output_device.clone();
        let stream_dev = rt.preset.stream_output_device.clone();
        let existing_routes = rt.preset.app_routes.clone();
        let existing_trims = rt.preset.app_trims.clone();
        let existing_hidden = rt.preset.hidden_apps.clone();
        let show_test_gen = rt.preset.show_test_gen;
        let existing_ducking = rt.preset.ducking;
        let existing_virt_mode = rt.preset.virtual_dsp_mode;
        let existing_native_virt = rt.preset.native_virtual_speakers;
        let existing_virt_sinks = rt.preset.channel_virtual_sinks.clone();
        let existing_hotkey = rt.preset.overlay_hotkey.clone();
        let existing_extra_hotkeys = rt.preset.extra_hotkeys.clone();
        let existing_quick_a = rt.preset.quick_output_a.clone();
        let existing_quick_b = rt.preset.quick_output_b.clone();
        let existing_auto_route = rt.preset.auto_route;
        let existing_auto_ignored = rt.preset.auto_route_ignored.clone();
        let existing_push_to = rt.preset.push_to.clone();
        let existing_osd = rt.preset.osd;
        let existing_chimes = rt.preset.chimes;
        let existing_sidetone = rt.preset.mic_sidetone_gain;
        let existing_mic_stream_mute = rt.preset.channels[ChannelId::Mic.index()].stream_mute;
        let in_devs: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].input_device.clone());
        let out_devs: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].output_device.clone());

        rt.preset = parsed;
        rt.preset.channels[ChannelId::Mic.index()].stream_mute = existing_mic_stream_mute;
        rt.preset.link_output_devices = link_outs;
        rt.preset.personal_output_device = personal_dev;
        rt.preset.stream_output_device = stream_dev;
        if rt.preset.app_routes.is_empty() {
            rt.preset.app_routes = existing_routes;
        }
        if rt.preset.app_trims.is_empty() {
            rt.preset.app_trims = existing_trims;
        }
        if rt.preset.hidden_apps.is_empty() {
            rt.preset.hidden_apps = existing_hidden;
        }
        rt.preset.show_test_gen = show_test_gen;
        rt.preset.ducking = existing_ducking;
        rt.preset.virtual_dsp_mode = existing_virt_mode;
        rt.preset.native_virtual_speakers = existing_native_virt;
        rt.preset.channel_virtual_sinks = existing_virt_sinks;
        rt.preset.overlay_hotkey = existing_hotkey;
        rt.preset.extra_hotkeys = existing_extra_hotkeys;
        rt.preset.quick_output_a = existing_quick_a;
        rt.preset.quick_output_b = existing_quick_b;
        rt.preset.auto_route = existing_auto_route;
        rt.preset.auto_route_ignored = existing_auto_ignored;
        rt.preset.push_to = existing_push_to;
        rt.preset.osd = existing_osd;
        rt.preset.chimes = existing_chimes;
        rt.preset.mic_sidetone_gain = existing_sidetone;
        for (i, d) in in_devs.into_iter().enumerate() {
            rt.preset.channels[i].input_device = d;
        }
        for (i, d) in out_devs.into_iter().enumerate() {
            rt.preset.channels[i].output_device = d;
        }
        rt.rebuild_routes_map();
        rt.mic_vol_dirty = true;
        rt.master_sync_dirty = true;
        let preset_copy = rt.preset.clone();
        rt.handle.push_preset(&preset_copy);
        save_last_session(&preset_copy);
        let next_mic_capture =
            !rt.preset.channels[ChannelId::Mic.index()].personal_mute || rt.preset.streamer_mode;
        (preset_copy, prev_mic_capture != next_mic_capture)
    };
    if needs_audio_rebuild {
        state.rebuild_audio();
    }
    Ok(preset_copy)
}

#[tauri::command]
fn preview_steelseries_sonar(db_path: Option<String>) -> Result<SonarPreview, String> {
    preview_sonar_setup(db_path.as_deref())
}

#[tauri::command]
fn import_steelseries_sonar(
    state: State<'_, AppState>,
    options: SonarImportOptions,
) -> Result<MixerPreset, String> {
    let imported = {
        let rt = state.runtime.lock().unwrap();
        build_imported_preset(&rt.preset, &options)?
    };

    let needs_audio_rebuild = {
        let mut rt = state.runtime.lock().unwrap();
        let dev_changed = rt.preset.personal_output_device != imported.personal_output_device
            || rt.preset.channels[ChannelId::Mic.index()].input_device
                != imported.channels[ChannelId::Mic.index()].input_device;
        rt.preset = imported.clone();
        rt.rebuild_routes_map();
        rt.mic_vol_dirty = true;
        rt.master_sync_dirty = true;
        rt.handle.push_preset(&imported);
        save_last_session(&imported);
        if options.save_as_preset {
            let _ = save_user_preset(imported.clone());
        }
        dev_changed
    };

    if needs_audio_rebuild {
        state.rebuild_audio();
    }

    Ok(imported)
}

#[tauri::command]
fn list_sonar_channel_presets(
    channel: ChannelId,
    db_path: Option<String>,
) -> Result<Vec<SonarConfigSummary>, String> {
    list_sonar_configs_for_channel(channel, db_path.as_deref())
}

#[tauri::command]
async fn pick_json_file(app: AppHandle, title: String) -> Result<Option<String>, String> {
    #[cfg(windows)]
    let owner_hwnd: isize = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
        .unwrap_or(0);
    #[cfg(not(windows))]
    let _ = app;

    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        {
            use std::ffi::OsStr;
            use std::os::windows::ffi::OsStrExt;
            use windows::core::{PCWSTR, PWSTR};
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::Controls::Dialogs::{
                GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
                OFN_PATHMUSTEXIST, OPENFILENAMEW,
            };

            let to_wide = |s: &str| -> Vec<u16> {
                OsStr::new(s).encode_wide().chain(Some(0)).collect()
            };

            // Double-null-terminated Win32 filter string
            let filter_str = "AudioMix JSON (*.json)\0*.json\0All Files (*.*)\0*.*\0\0";
            let filter_w: Vec<u16> = filter_str.encode_utf16().collect();
            let title_w = to_wide(&title);
            let init_dir_w = dirs::download_dir()
                .map(|p| to_wide(&p.to_string_lossy()))
                .unwrap_or_else(|| vec![0]);
            let mut file_buf = vec![0u16; 4096];

            let mut ofn = OPENFILENAMEW {
                lStructSize: core::mem::size_of::<OPENFILENAMEW>() as u32,
                hwndOwner: HWND(owner_hwnd as *mut core::ffi::c_void),
                lpstrFilter: PCWSTR(filter_w.as_ptr()),
                nFilterIndex: 1,
                lpstrFile: PWSTR(file_buf.as_mut_ptr()),
                nMaxFile: file_buf.len() as u32,
                lpstrInitialDir: if init_dir_w.len() > 1 {
                    PCWSTR(init_dir_w.as_ptr())
                } else {
                    PCWSTR::null()
                },
                lpstrTitle: PCWSTR(title_w.as_ptr()),
                Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
                ..Default::default()
            };

            let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
            if !ok {
                return Ok(None);
            }
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
            if end == 0 {
                return Ok(None);
            }
            let chosen = String::from_utf16_lossy(&file_buf[..end]);
            let content = std::fs::read_to_string(&chosen)
                .map_err(|e| format!("Failed to read '{chosen}': {e}"))?;
            Ok(Some(content))
        }
        #[cfg(not(windows))]
        {
            let _ = title;
            Ok(None)
        }
    })
    .await
    .map_err(|e| format!("File dialog task failed: {e}"))?
}

#[tauri::command]
fn save_export_file(
    file_stem: String,
    extension: String,
    content: String,
) -> Result<String, String> {
    let dir = dirs::download_dir()
        .or_else(dirs::document_dir)
        .or_else(dirs::home_dir)
        .ok_or_else(|| "Could not locate Downloads folder".to_string())?;
    let _ = std::fs::create_dir_all(&dir);

    let safe_stem: String = file_stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .to_string();
    let base = if safe_stem.is_empty() {
        "audiomix_export".to_string()
    } else {
        safe_stem
    };
    let ext = extension.trim_start_matches('.');

    let mut candidate = dir.join(format!("{base}.{ext}"));
    let mut n = 1u32;
    while candidate.exists() && n < 999 {
        candidate = dir.join(format!("{base} ({n}).{ext}"));
        n += 1;
    }

    std::fs::write(&candidate, content)
        .map_err(|e| format!("Failed to save export file: {e}"))?;
    Ok(candidate.to_string_lossy().into_owned())
}

#[tauri::command]
fn reveal_in_explorer(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        // Pass `/select,<path>` as a single raw argument so spaces in paths never break explorer.exe
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.replace('"', "")))
            .spawn()
            .map_err(|e| format!("Failed to open File Explorer: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(())
    }
}

#[derive(Debug, Clone, serde::Serialize)]
struct UpdateCheckResult {
    status: String,
    current_version: String,
    latest_version: Option<String>,
    release_notes: Option<String>,
    download_url: Option<String>,
    asset_name: Option<String>,
    release_url: String,
    message: String,
}

fn parse_semver_tuple(raw: &str) -> Option<(u32, u32, u32)> {
    let cleaned = raw
        .trim()
        .trim_start_matches("audio_v")
        .trim_start_matches('v')
        .trim_start_matches('V');
    let main_part = cleaned.split('-').next().unwrap_or(cleaned);
    let mut parts = main_part.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

#[tauri::command]
async fn check_for_updates() -> UpdateCheckResult {
    const RELEASES_URL: &str = "https://github.com/twjohn/audiomix/releases";
    const API_URL: &str = "https://api.github.com/repos/twjohn/audiomix/releases/latest";
    let current = env!("CARGO_PKG_VERSION").to_string();

    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;

            let ps_script = format!(
                "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
                 $ProgressPreference='SilentlyContinue'; \
                 try {{ \
                   $r = Invoke-RestMethod -Uri '{API_URL}' -Headers @{{'User-Agent'='AudioMix/{current}'}} -TimeoutSec 8; \
                   $r | ConvertTo-Json -Depth 6 -Compress \
                 }} catch {{ \
                   $code = if ($_.Exception.Response) {{ [int]$_.Exception.Response.StatusCode }} else {{ 0 }}; \
                   Write-Output ('__HTTP_ERR__:' + $code) \
                 }}"
            );

            let out = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps_script])
                .creation_flags(CREATE_NO_WINDOW)
                .output();

            let Ok(output) = out else {
                return UpdateCheckResult {
                    status: "private_or_unavailable".to_string(),
                    current_version: current,
                    latest_version: None,
                    release_notes: None,
                    download_url: None,
                    asset_name: None,
                    release_url: RELEASES_URL.to_string(),
                    message: "Could not reach GitHub Releases. Open GitHub Releases to check manually.".to_string(),
                };
            };

            let stdout: String = String::from_utf8_lossy(&output.stdout)
                .trim_start_matches('\u{FEFF}')
                .trim()
                .chars()
                .filter(|&c| c >= ' ' || c == '\n' || c == '\r' || c == '\t')
                .collect();
            if stdout.is_empty() || stdout.starts_with("__HTTP_ERR__:") {
                let is_404 = stdout.ends_with(":404");
                return UpdateCheckResult {
                    status: "private_or_unavailable".to_string(),
                    current_version: current,
                    latest_version: None,
                    release_notes: None,
                    download_url: None,
                    asset_name: None,
                    release_url: RELEASES_URL.to_string(),
                    message: if is_404 {
                        "GitHub repository is private or has no public release yet. Open GitHub Releases while signed in to check."
                            .to_string()
                    } else {
                        "Unable to reach GitHub right now. Check your internet connection or open GitHub Releases."
                            .to_string()
                    },
                };
            }

            let Ok(val) = serde_json::from_str::<serde_json::Value>(&stdout) else {
                return UpdateCheckResult {
                    status: "private_or_unavailable".to_string(),
                    current_version: current,
                    latest_version: None,
                    release_notes: None,
                    download_url: None,
                    asset_name: None,
                    release_url: RELEASES_URL.to_string(),
                    message: "Unexpected response from GitHub Releases API.".to_string(),
                };
            };

            let tag = val
                .get("tag_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let html_url = val
                .get("html_url")
                .and_then(|v| v.as_str())
                .unwrap_or(RELEASES_URL)
                .to_string();
            let notes = val
                .get("body")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let mut download_url = None;
            let mut asset_name = None;
            if let Some(assets) = val.get("assets").and_then(|v| v.as_array()) {
                for a in assets {
                    let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    if name.to_ascii_lowercase().ends_with("-setup.exe")
                        || name.to_ascii_lowercase().ends_with("_setup.exe")
                        || name.to_ascii_lowercase().ends_with(".exe")
                    {
                        download_url = a
                            .get("browser_download_url")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        asset_name = Some(name.to_string());
                        break;
                    }
                }
            }

            let latest_clean = tag
                .trim_start_matches("audio_v")
                .trim_start_matches('v')
                .to_string();
            let cur_sem = parse_semver_tuple(&current).unwrap_or((0, 0, 0));
            let lat_sem = parse_semver_tuple(&tag).unwrap_or(cur_sem);
            let is_newer = lat_sem > cur_sem;

            if is_newer {
                UpdateCheckResult {
                    status: "update_available".to_string(),
                    current_version: current,
                    latest_version: Some(latest_clean.clone()),
                    release_notes: notes,
                    download_url,
                    asset_name,
                    release_url: html_url,
                    message: format!("AudioMix v{latest_clean} is available!"),
                }
            } else {
                UpdateCheckResult {
                    status: "up_to_date".to_string(),
                    current_version: current.clone(),
                    latest_version: Some(latest_clean),
                    release_notes: notes,
                    download_url,
                    asset_name,
                    release_url: html_url,
                    message: format!("You're up to date (v{current})."),
                }
            }
        }
        #[cfg(not(windows))]
        {
            UpdateCheckResult {
                status: "private_or_unavailable".to_string(),
                current_version: current,
                latest_version: None,
                release_notes: None,
                download_url: None,
                asset_name: None,
                release_url: RELEASES_URL.to_string(),
                message: "Open GitHub Releases to check for updates.".to_string(),
            }
        }
    })
    .await
    .unwrap_or_else(|_| UpdateCheckResult {
        status: "private_or_unavailable".to_string(),
        current_version: env!("CARGO_PKG_VERSION").to_string(),
        latest_version: None,
        release_notes: None,
        download_url: None,
        asset_name: None,
        release_url: RELEASES_URL.to_string(),
        message: "Update check failed.".to_string(),
    })
}

#[tauri::command]
async fn download_and_run_update(
    app: AppHandle,
    download_url: String,
    file_name: String,
) -> Result<String, String> {
    let url_ok = download_url.starts_with("https://github.com/twjohn/audiomix/")
        || download_url.starts_with("https://objects.githubusercontent.com/");
    if !url_ok {
        return Err("Blocked untrusted update download URL.".to_string());
    }

    let app_for_cleanup = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;

            let safe_name: String = file_name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                .collect();
            let final_name = if safe_name.to_ascii_lowercase().ends_with(".exe") {
                safe_name
            } else {
                "AudioMix_update_x64-setup.exe".to_string()
            };

            let dir = std::env::temp_dir().join("AudioMixUpdate");
            let _ = std::fs::create_dir_all(&dir);
            let dest = dir.join(&final_name);
            let dest_str = dest.to_string_lossy().to_string();

            let escaped_url = download_url.replace('\'', "''");
            let escaped_dest = dest_str.replace('\'', "''");
            let ps_script = format!(
                "$ProgressPreference='SilentlyContinue'; \
                 Invoke-WebRequest -Uri '{escaped_url}' -OutFile '{escaped_dest}' -UseBasicParsing -TimeoutSec 120"
            );

            let status = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps_script])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("Failed to start installer download: {e}"))?;

            if !status.success() || !dest.exists() {
                return Err("Failed to download update installer from GitHub.".to_string());
            }

            // Flush session, unmute PTT mic, and detach virtual speakers cleanly BEFORE the
            // NSIS installer terminates AudioMix.exe during the in-place upgrade.
            cleanup_on_exit(&app_for_cleanup);

            // Launch NSIS in passive in-place update mode:
            //   /P      = single automatic progress bar (skips Welcome/Directory/Finish prompts)
            //   /UPDATE = upgrades in place without spawning a separate uninstaller window
            //   /R      = relaunches AudioMix automatically once installation finishes
            std::process::Command::new("cmd")
                .args(["/C", "start", "", &dest_str, "/P", "/UPDATE", "/R"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Downloaded update to {dest_str}, but failed to launch: {e}"))?;

            Ok(dest_str)
        }
        #[cfg(not(windows))]
        {
            let _ = (app_for_cleanup, download_url, file_name);
            Err("In-app installer launch is supported on Windows only.".to_string())
        }
    })
    .await
    .map_err(|e| format!("Update download task failed: {e}"))?
}

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
fn open_releases_page() -> Result<(), String> {
    const RELEASES_URL: &str = "https://github.com/twjohn/audiomix/releases";
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", RELEASES_URL])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err(format!("Open {RELEASES_URL} in your browser"))
    }
}

#[tauri::command]
fn get_autostart_enabled() -> bool {
    is_autostart_enabled()
}

#[tauri::command]
fn set_autostart(enabled: bool) -> Result<bool, String> {
    set_autostart_enabled(enabled)
}

#[tauri::command]
async fn install_boot_task() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(install_elevated_boot_task)
        .await
        .map_err(|e| format!("Boot task setup failed: {e}"))?
}

#[tauri::command]
fn uninstall_audiomix(
    app: AppHandle,
    keep_data: bool,
    remove_usbip_driver: bool,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::path::PathBuf;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("uninstall.exe"));
            }
        }
        candidates.push(PathBuf::from(r"C:\Program Files\AudioMix\uninstall.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\AudioMix\uninstall.exe"));

        let uninstaller = candidates
            .into_iter()
            .find(|p| p.is_file())
            .ok_or_else(|| {
                "Could not find AudioMix's uninstall.exe. Use Windows Settings -> Apps -> Installed Apps to uninstall."
                    .to_string()
            })?;

        // Cleanly restore physical speakers, unmute any PTT mic, detach virtual speakers,
        // and flush session state BEFORE handing off to uninstall.exe.
        cleanup_on_exit(&app);

        let uninst_escaped = uninstaller.to_string_lossy().replace('\'', "''");
        let uninst_args = if keep_data {
            "'/P'"
        } else {
            "'/P', '/DELETEAPPDATA'"
        };
        let delete_data_ps = if keep_data {
            String::new()
        } else {
            r#"
$roaming = Join-Path $env:APPDATA 'AudioMix'
if (Test-Path $roaming) { Remove-Item -LiteralPath $roaming -Recurse -Force -ErrorAction SilentlyContinue }
$local = Join-Path $env:LOCALAPPDATA 'com.audiomix.desktop'
if (Test-Path $local) { Remove-Item -LiteralPath $local -Recurse -Force -ErrorAction SilentlyContinue }
"#
            .to_string()
        };
        let remove_driver_ps = if remove_usbip_driver {
            r#"
foreach ($u in @('C:\Program Files\USBip\unins000.exe', 'C:\Program Files (x86)\USBip\unins000.exe')) {
  if (Test-Path $u) {
    Start-Process -FilePath $u -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART' -Wait -WindowStyle Hidden -ErrorAction SilentlyContinue
    break
  }
}
"#
            .to_string()
        } else {
            String::new()
        };

        let ps_script = format!(
            "Start-Sleep -Milliseconds 450; \
             $p = Start-Process -FilePath '{uninst_escaped}' -ArgumentList {uninst_args} -PassThru; \
             if ($p) {{ $p.WaitForExit() }}; \
             Start-Sleep -Milliseconds 300; \
             {delete_data_ps} \
             {remove_driver_ps}"
        );

        std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &ps_script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to launch uninstaller: {e}"))?;

        app.exit(0);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, keep_data, remove_usbip_driver);
        Err("In-app uninstall is supported on Windows only.".to_string())
    }
}

#[tauri::command]
fn apply_sonar_channel_preset(
    state: State<'_, AppState>,
    channel: ChannelId,
    config_id: String,
    db_path: Option<String>,
) -> Result<MixerPreset, String> {
    let (_name, data) = load_sonar_config_dsp(channel, &config_id, db_path.as_deref())?;
    let mut rt = state.runtime.lock().unwrap();
    apply_sonar_dsp_json(&mut rt.preset.channels[channel.index()], &data);
    let preset_copy = rt.preset.clone();
    rt.handle.push_preset(&preset_copy);
    save_last_session(&preset_copy);
    Ok(preset_copy)
}

fn linear_peak_to_db(peak: f32) -> f32 {
    if peak <= 1e-5 {
        -96.0
    } else {
        (20.0 * peak.log10()).clamp(-96.0, 6.0)
    }
}

fn merge_channel_peak(
    meter: &mut audio_engine::protocol::ChannelMeter,
    peak_l: f32,
    peak_r: f32,
) {
    if peak_l > 1e-5 || peak_r > 1e-5 {
        let db_l = linear_peak_to_db(peak_l);
        let db_r = linear_peak_to_db(peak_r);
        if db_l > meter.peak_l_db {
            meter.peak_l_db = db_l;
            meter.rms_l_db = meter.rms_l_db.max((db_l - 4.5).max(-96.0));
        }
        if db_r > meter.peak_r_db {
            meter.peak_r_db = db_r;
            meter.rms_r_db = meter.rms_r_db.max((db_r - 4.5).max(-96.0));
        }
        if peak_l >= 0.99 || peak_r >= 0.99 {
            meter.clipping = true;
        }
    }
}

fn is_window_active(win: &tauri::WebviewWindow) -> bool {
    win.is_visible().unwrap_or(false) && !win.is_minimized().unwrap_or(false)
}

fn spawn_telemetry_and_session_worker(app: AppHandle) {
    let latest_win_peaks = Arc::new(Mutex::new(WindowsPeakSnapshot::default()));
    let loopback_active = Arc::new(AtomicBool::new(false));
    let loopback_snap = spawn_wasapi_loopback_analyzer(Arc::clone(&loopback_active));
    // 0 = paused (hidden / native-only idle), 1 = mic-only (skips all render endpoints/sessions), 2 = full playback + mic
    let meter_sampler_mode = Arc::new(AtomicU8::new(0));

    // Dedicated non-real-time Windows WASAPI meter sampler thread (automatically pauses to 0% CPU
    // when both windows are hidden & ducking is off, and skips render endpoints in Native Speakers mode).
    {
        let app_meter = app.clone();
        let peaks_out = Arc::clone(&latest_win_peaks);
        let mode_flag = Arc::clone(&meter_sampler_mode);
        std::thread::spawn(move || {
            let mut sampler = WindowsMeterSampler::new();
            let mut cleared_idle = false;
            loop {
                let mode = mode_flag.load(Ordering::Relaxed);
                if mode == 0 {
                    if !cleared_idle {
                        if let Ok(mut guard) = peaks_out.lock() {
                            *guard = WindowsPeakSnapshot::default();
                        }
                        cleared_idle = true;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                }
                cleared_idle = false;
                std::thread::sleep(Duration::from_millis(if mode == 1 { 50 } else { 40 }));
                let (routes, mic_dev) = {
                    let Some(state) = app_meter.try_state::<AppState>() else {
                        continue;
                    };
                    let rt = state.runtime.lock().unwrap();
                    (
                        if mode == 2 {
                            rt.routes.clone()
                        } else {
                            HashMap::new()
                        },
                        rt.preset.channels[ChannelId::Mic.index()]
                            .input_device
                            .clone(),
                    )
                };
                let snap = sampler.sample_filtered(&routes, mic_dev.as_deref(), mode == 2);
                if let Ok(mut guard) = peaks_out.lock() {
                    *guard = snap;
                }
            }
        });
    }

    std::thread::spawn(move || {
        let mut last_session_sync = Instant::now();
        let mut last_hotplug_check = Instant::now();
        let mut last_mic_poll = Instant::now();
        let mut last_sys_master_poll = Instant::now();
        let mut last_sys_master: Option<(f32, bool)> = None;
        let mut sys_master_mon = SystemMasterMonitor::new();
        let mut last_dsp_frame = MeterFrame::default();
        let mut last_render_sig: Option<(Vec<String>, Option<String>)> = None;

        // Non-RT DSP FFT & ITU-R BS.1770-4 LUFS analyzers (fed via lock-free SPSC tap_rx)
        let mut dsp_spectrum = SpectrumAnalyzer::new(48_000.0);
        let mut dsp_mic_lufs = LufsMeter::new(48_000.0);
        let mut dsp_master_lufs = LufsMeter::new(48_000.0);
        let mut dsp_mono_scratch: Vec<f32> = Vec::with_capacity(4096);
        // Fallback 3.0 s mic loudness ring (60 x ~50 ms) when MON & Streamer Mode are off
        let mut win_mic_sq_ring = [0.0_f64; 60];
        let mut win_mic_sq_pos = 0usize;
        // Auto-Ducking (Voice Priority) envelope state
        let mut duck_media_gain: f32 = 1.0;
        let mut duck_game_gain: f32 = 1.0;
        let mut last_sent_duck_media: f32 = 1.0;
        let mut last_sent_duck_game: f32 = 1.0;
        let mut duck_session_pending = false;
        let mut voice_onset: Option<Instant> = None;
        let mut last_voice_trigger: Option<Instant> = None;
        let mut last_duck_session_sync = Instant::now();
        let mut last_native_reattach = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now);
        let native_reattach_busy = Arc::new(AtomicBool::new(false));
        let mut tick_count: u64 = 0;

        loop {
            let main_win = app.get_webview_window("main");
            let overlay_win = app.get_webview_window("overlay");
            let main_vis = main_win.as_ref().map(is_window_active).unwrap_or(false);
            let overlay_vis = overlay_win.as_ref().map(is_window_active).unwrap_or(false);
            let any_vis = main_vis || overlay_vis;

            // Adaptive cadence: ~40 Hz when UI or Game Bar HUD is visible, ~20 Hz when hidden in tray
            std::thread::sleep(Duration::from_millis(if any_vis { 25 } else { 50 }));
            tick_count = tick_count.wrapping_add(1);

            let Some(state) = app.try_state::<AppState>() else {
                continue;
            };

            let (mic_dsp_active, native_virt, playback_live_dsp, selected_ch, duck_cfg) = {
                let rt = state.runtime.lock().unwrap();
                let mic = &rt.preset.channels[ChannelId::Mic.index()];
                let active =
                    mic.test_signal != TestSignalType::Off || rt.stream_meta.mic_capture_active;
                let nv = rt.preset.native_virtual_speakers;
                let pb_live: [bool; 4] = core::array::from_fn(|i| {
                    nv || (rt.preset.virtual_dsp_mode && rt.preset.channels[i].input_device.is_some())
                });
                (active, nv, pb_live, rt.selected_channel, rt.preset.ducking)
            };

            // Gate background loopback capture & COM meter polling so idle tray CPU stays near 0%
            loopback_active.store(any_vis && !native_virt, Ordering::Relaxed);
            let desired_sampler_mode: u8 = if native_virt {
                if !mic_dsp_active && (any_vis || (duck_cfg.enabled && duck_cfg.trigger_mic)) {
                    1
                } else {
                    0
                }
            } else if any_vis || duck_cfg.enabled {
                2
            } else {
                0
            };
            meter_sampler_mode.store(desired_sampler_mode, Ordering::Relaxed);

            // 1. Drain latest DSP meter frames, peak-merging any multiple 60 Hz frames in this tick
            // so transient voice/audio peaks are never dropped before reaching meters or Mic Check.
            {
                let mut rx = state.meter_rx.lock().unwrap();
                let mut drained = false;
                let mut acc = MeterFrame::default();
                while let Some(frame) = rx.try_pop() {
                    if !drained {
                        acc = frame;
                        drained = true;
                    } else {
                        for i in 0..NUM_CHANNELS {
                            acc.channels[i].peak_l_db =
                                acc.channels[i].peak_l_db.max(frame.channels[i].peak_l_db);
                            acc.channels[i].peak_r_db =
                                acc.channels[i].peak_r_db.max(frame.channels[i].peak_r_db);
                            acc.channels[i].rms_l_db =
                                acc.channels[i].rms_l_db.max(frame.channels[i].rms_l_db);
                            acc.channels[i].rms_r_db =
                                acc.channels[i].rms_r_db.max(frame.channels[i].rms_r_db);
                            acc.channels[i].gain_reduction_db = acc.channels[i]
                                .gain_reduction_db
                                .min(frame.channels[i].gain_reduction_db);
                            acc.channels[i].leveler_gain_db = frame.channels[i].leveler_gain_db;
                            acc.channels[i].gate_open =
                                acc.channels[i].gate_open || frame.channels[i].gate_open;
                            acc.channels[i].clipping =
                                acc.channels[i].clipping || frame.channels[i].clipping;
                        }
                        acc.personal_master.peak_l_db =
                            acc.personal_master.peak_l_db.max(frame.personal_master.peak_l_db);
                        acc.personal_master.peak_r_db =
                            acc.personal_master.peak_r_db.max(frame.personal_master.peak_r_db);
                        acc.personal_master.rms_l_db =
                            acc.personal_master.rms_l_db.max(frame.personal_master.rms_l_db);
                        acc.personal_master.rms_r_db =
                            acc.personal_master.rms_r_db.max(frame.personal_master.rms_r_db);
                        acc.personal_master.clipping =
                            acc.personal_master.clipping || frame.personal_master.clipping;
                        acc.stream_master.peak_l_db =
                            acc.stream_master.peak_l_db.max(frame.stream_master.peak_l_db);
                        acc.stream_master.peak_r_db =
                            acc.stream_master.peak_r_db.max(frame.stream_master.peak_r_db);
                        acc.stream_master.rms_l_db =
                            acc.stream_master.rms_l_db.max(frame.stream_master.rms_l_db);
                        acc.stream_master.rms_r_db =
                            acc.stream_master.rms_r_db.max(frame.stream_master.rms_r_db);
                        acc.stream_master.clipping =
                            acc.stream_master.clipping || frame.stream_master.clipping;
                        acc.mic_test_status = frame.mic_test_status;
                        acc.mic_test_progress = frame.mic_test_progress;
                        acc.callback_load_pct = frame.callback_load_pct;
                        acc.xrun_count = frame.xrun_count;
                        acc.sample_rate = frame.sample_rate;
                        acc.buffer_frames = frame.buffer_frames;
                    }
                }
                if drained {
                    last_dsp_frame = acc;
                }
            }
            let sr = last_dsp_frame.sample_rate.max(8_000) as f32;
            dsp_spectrum.set_sample_rate(sr);
            dsp_mic_lufs.set_sample_rate(sr);
            dsp_master_lufs.set_sample_rate(sr);

            // Always drain the lock-free tap ring so RT never stalls, but skip FFT & LUFS math when hidden!
            dsp_mono_scratch.clear();
            {
                let mut tap = state.tap_rx.lock().unwrap();
                if main_vis {
                    while let Some([sel_mono, mic_l, mic_r, master_l, master_r]) = tap.try_pop() {
                        dsp_mono_scratch.push(sel_mono);
                        dsp_mic_lufs.push_stereo(mic_l, mic_r);
                        dsp_master_lufs.push_stereo(master_l, master_r);
                    }
                } else if overlay_vis {
                    while let Some([_sel_mono, _mic_l, _mic_r, master_l, master_r]) = tap.try_pop() {
                        dsp_master_lufs.push_stereo(master_l, master_r);
                    }
                } else {
                    while tap.try_pop().is_some() {}
                }
            }
            if main_vis {
                if !dsp_mono_scratch.is_empty() {
                    dsp_spectrum.push_samples(&dsp_mono_scratch);
                } else {
                    dsp_spectrum.decay_step();
                }
            }

            let win_peaks = if desired_sampler_mode != 0 {
                latest_win_peaks.lock().map(|g| *g).unwrap_or_default()
            } else {
                WindowsPeakSnapshot::default()
            };
            let lb = if any_vis && !native_virt {
                loopback_snap.lock().map(|g| *g).unwrap_or_default()
            } else {
                Default::default()
            };

            // Update 3-second Windows Mic loudness estimate only when Main window is visible
            if main_vis && tick_count % 2 == 0 {
                let mp = win_peaks.channels_l[ChannelId::Mic.index()]
                    .max(win_peaks.channels_r[ChannelId::Mic.index()]);
                // Convert peak to approximate speech RMS energy (-6 dB crest factor -> 0.5 amplitude)
                let est_rms = (mp as f64) * 0.5;
                win_mic_sq_ring[win_mic_sq_pos] = est_rms * est_rms;
                win_mic_sq_pos = (win_mic_sq_pos + 1) % win_mic_sq_ring.len();
            }

            let mut merged = last_dsp_frame;
            if desired_sampler_mode != 0 {
                for idx in 0..NUM_CHANNELS {
                    // When Mic DSP or Native/Virtual Playback DSP is actively processing this channel,
                    // keep the true post-DSP/post-fader/post-mute meter instead of mixing in pre-DSP Windows peaks.
                    if idx == ChannelId::Mic.index() && mic_dsp_active {
                        continue;
                    }
                    if idx < 4 && playback_live_dsp[idx] {
                        continue;
                    }
                    merge_channel_peak(
                        &mut merged.channels[idx],
                        win_peaks.channels_l[idx],
                        win_peaks.channels_r[idx],
                    );
                }
                if !playback_live_dsp.iter().any(|&b| b) {
                    merge_channel_peak(
                        &mut merged.personal_master,
                        win_peaks.master_l,
                        win_peaks.master_r,
                    );
                }
            }

            // Populate ITU-R BS.1770-4 Short-Term LUFS for Master Bus & Mic only when a window can display it
            if any_vis {
                merged.master_lufs = dsp_master_lufs.short_term_lufs().max(lb.master_lufs);
            }
            if main_vis {
                merged.mic_lufs = if mic_dsp_active {
                    dsp_mic_lufs.short_term_lufs()
                } else {
                    let avg_sq: f64 =
                        win_mic_sq_ring.iter().sum::<f64>() / (win_mic_sq_ring.len() as f64);
                    if avg_sq <= 1e-10 {
                        -96.0
                    } else {
                        (-0.691 + 10.0 * (avg_sq * 2.0).log10()).clamp(-70.0, 3.0) as f32
                    }
                };
            }

            // Auto-Ducking (Voice Priority): smoothly attenuate Media and/or Game while Chat or Mic speaks
            // Includes a sustained-duration Ping Filter (`min_trigger_ms`) so brief notification chimes don't trip ducking.
            if duck_cfg.enabled {
                let chat_peak = merged.channels[ChannelId::Chat.index()]
                    .peak_l_db
                    .max(merged.channels[ChannelId::Chat.index()].peak_r_db);
                let mic_peak = merged.channels[ChannelId::Mic.index()]
                    .peak_l_db
                    .max(merged.channels[ChannelId::Mic.index()].peak_r_db);
                let above_thresh = (duck_cfg.trigger_chat && chat_peak > duck_cfg.threshold_db)
                    || (duck_cfg.trigger_mic && mic_peak > duck_cfg.threshold_db);

                let already_in_hold = last_voice_trigger
                    .map(|t| {
                        t.elapsed().as_secs_f32() * 1000.0
                            < duck_cfg.release_ms.clamp(120.0, 3000.0)
                    })
                    .unwrap_or(false);

                if above_thresh {
                    let onset = *voice_onset.get_or_insert_with(Instant::now);
                    let min_ms = duck_cfg.min_trigger_ms.clamp(0.0, 500.0);
                    if already_in_hold || onset.elapsed().as_secs_f32() * 1000.0 >= min_ms {
                        last_voice_trigger = Some(Instant::now());
                    }
                } else {
                    voice_onset = None;
                }

                let in_hold = last_voice_trigger
                    .map(|t| {
                        t.elapsed().as_secs_f32() * 1000.0
                            < duck_cfg.release_ms.clamp(120.0, 3000.0)
                    })
                    .unwrap_or(false);

                let atten_lin = db_to_linear(duck_cfg.reduction_db.clamp(-24.0, -3.0));
                let target_media = if in_hold && duck_cfg.target_media {
                    atten_lin
                } else {
                    1.0
                };
                let target_game = if in_hold && duck_cfg.target_game {
                    atten_lin
                } else {
                    1.0
                };

                // Scale smoothing step for 25 ms (visible) vs 50 ms (hidden) tick cadence
                let (atk, rel) = if any_vis { (0.45, 0.12) } else { (0.68, 0.22) };
                let step_m = if target_media < duck_media_gain { atk } else { rel };
                let step_g = if target_game < duck_game_gain { atk } else { rel };
                duck_media_gain += (target_media - duck_media_gain) * step_m;
                duck_game_gain += (target_game - duck_game_gain) * step_g;
                if (1.0 - duck_media_gain).abs() < 0.005 {
                    duck_media_gain = 1.0;
                }
                if (1.0 - duck_game_gain).abs() < 0.005 {
                    duck_game_gain = 1.0;
                }
            } else {
                duck_media_gain = 1.0;
                duck_game_gain = 1.0;
                voice_onset = None;
                last_voice_trigger = None;
            }

            if (duck_media_gain - last_sent_duck_media).abs() > 0.006
                || (duck_game_gain - last_sent_duck_game).abs() > 0.006
            {
                last_sent_duck_media = duck_media_gain;
                last_sent_duck_game = duck_game_gain;
                duck_session_pending = true;
                let mut rt = state.runtime.lock().unwrap();
                rt.duck_media_gain = duck_media_gain;
                rt.duck_game_gain = duck_game_gain;
                rt.handle.send(EngineCommand::SetDuckingGain {
                    media_gain: duck_media_gain,
                    game_gain: duck_game_gain,
                });
            }
            if duck_session_pending
                && (last_duck_session_sync.elapsed() >= Duration::from_millis(60)
                    || ((duck_media_gain - 1.0).abs() < 1e-4
                        && (duck_game_gain - 1.0).abs() < 1e-4))
            {
                duck_session_pending = false;
                last_duck_session_sync = Instant::now();
                state.runtime.lock().unwrap().sessions_dirty = true;
            }

            let min_duck = duck_media_gain.min(duck_game_gain);
            merged.ducking_active = duck_cfg.enabled && min_duck < 0.96;
            merged.ducking_db = if min_duck < 0.995 {
                (20.0 * min_duck.log10()).clamp(-24.0, 0.0)
            } else {
                0.0
            };

            // Emit meter frames ONLY to currently visible windows (0 IPC wakes when hidden in tray!)
            if main_vis {
                if let Some(ref w) = main_win {
                    let _ = w.emit("mixer://meters", merged);
                }
            }
            if overlay_vis {
                if let Some(ref w) = overlay_win {
                    let _ = w.emit("mixer://meters", merged);
                }
            }

            // Emit 64-bin FFT spectrum at ~20 Hz ONLY to Main window when visible
            if main_vis && tick_count % 2 == 0 {
                let sel_idx = selected_ch.index();
                let sel_peak_db = merged.channels[sel_idx]
                    .peak_l_db
                    .max(merged.channels[sel_idx].peak_r_db);
                let bins: [f32; SPECTRUM_BINS] = if dsp_spectrum.peak_bin_db() > -68.0 {
                    dsp_spectrum.bins()
                } else if selected_ch != ChannelId::Mic
                    && sel_peak_db > -56.0
                    && lb.peak_bin_db > -68.0
                {
                    lb.bins
                } else {
                    [SPECTRUM_FLOOR_DB; SPECTRUM_BINS]
                };
                if let Some(ref w) = main_win {
                    let _ = w.emit("mixer://spectrum", bins.to_vec());
                }
            }

            // 1a. Apply pending hardware mic volume updates (from MIC Fader or MIC Input Gain)
            let mic_vol_update = {
                let mut rt = state.runtime.lock().unwrap();
                if rt.mic_vol_dirty {
                    rt.mic_vol_dirty = false;
                    Some((
                        rt.preset.channels[ChannelId::Mic.index()]
                            .input_device
                            .clone(),
                        rt.mic_target_scalar(),
                    ))
                } else {
                    None
                }
            };
            if let Some((mic_dev, scalar)) = mic_vol_update {
                let _ = set_hardware_mic_volume(mic_dev.as_deref(), scalar);
            }

            // 1b. Poll Windows hardware microphone mute state every 350 ms so external toggles
            // (Windows Settings, Discord, keyboard mic-mute keys) stay synced with DSP, UI & Alias LED
            if last_mic_poll.elapsed() >= Duration::from_millis(350) {
                last_mic_poll = Instant::now();
                if let Ok(_mute_guard) = state.mic_mute_lock.try_lock() {
                    let mic_dev = {
                        let rt = state.runtime.lock().unwrap();
                        rt.preset.channels[ChannelId::Mic.index()]
                            .input_device
                            .clone()
                    };
                    let status = get_hardware_mic_status(mic_dev.as_deref());
                    let cur_code: u8 = if status.muted { 2 } else { 1 };
                    let prev_synced = state.last_synced_mic_muted.load(Ordering::Acquire);
                    if prev_synced != cur_code {
                        let was_known = prev_synced != 0;
                        state
                            .last_synced_mic_muted
                            .store(cur_code, Ordering::Release);
                        let muted_flag = status.muted;
                        {
                            let mut rt = state.runtime.lock().unwrap();
                            if rt.preset.channels[ChannelId::Mic.index()].stream_mute != muted_flag {
                                rt.preset.channels[ChannelId::Mic.index()].stream_mute = muted_flag;
                                rt.handle.send(EngineCommand::SetBusMute {
                                    ch: ChannelId::Mic,
                                    bus: BusId::Stream,
                                    muted: muted_flag,
                                });
                            }
                        }
                        if was_known
                            && status.available
                            && status.device_name.to_ascii_lowercase().contains("alias")
                        {
                            let _ = set_alias_hardware_mute(muted_flag);
                        }
                        let _ = app.emit("mixer://mic-hw-status", status);
                        refresh_tray_ui(&app, Some(muted_flag));
                    }
                }
            }

            // 1c. Two-way Windows System Volume (Keyboard Vol+/Vol-/Mute & Taskbar Slider) <-> AudioMix Master Bus
            // Only active when Master is handled at the endpoint (`link_output_devices || virtual_dsp_mode ||
            // native_virtual_speakers`); in unlinked App-Mix mode Master is applied per-session so we avoid
            // double-attenuating apps on the default endpoint.
            let (master_external, master_push) = {
                let mut rt = state.runtime.lock().unwrap();
                let ext = rt.preset.link_output_devices
                    || rt.preset.virtual_dsp_mode
                    || rt.preset.native_virtual_speakers;
                let push = if rt.master_sync_dirty {
                    rt.master_sync_dirty = false;
                    if ext {
                        let scalar = (rt.preset.personal_master_fader / 0.75).clamp(0.0, 1.0);
                        Some((scalar, rt.preset.personal_master_mute))
                    } else {
                        None
                    }
                } else {
                    None
                };
                (ext, push)
            };
            if !master_external {
                last_sys_master = None;
            } else if let Some((scalar, muted)) = master_push {
                let actual = sys_master_mon.set(scalar, muted).unwrap_or(scalar);
                last_sys_master = Some((actual, muted));
                last_sys_master_poll = Instant::now();
            } else if last_sys_master_poll.elapsed() >= Duration::from_millis(80) {
                last_sys_master_poll = Instant::now();
                if let Some((sys, endpoint_switched)) = sys_master_mon.get_checked() {
                    if endpoint_switched {
                        let (scalar, muted) = {
                            let rt = state.runtime.lock().unwrap();
                            (
                                (rt.preset.personal_master_fader / 0.75).clamp(0.0, 1.0),
                                rt.preset.personal_master_mute,
                            )
                        };
                        let actual = sys_master_mon.set(scalar, muted).unwrap_or(scalar);
                        last_sys_master = Some((actual, muted));
                    } else if let Some((prev_scalar, prev_muted)) = last_sys_master {
                        let scalar_changed = (sys.scalar - prev_scalar).abs() > 0.004;
                        let mute_changed = sys.muted != prev_muted;
                        if scalar_changed || mute_changed {
                            last_sys_master = Some((sys.scalar, sys.muted));
                            let (new_fader, new_mute) = {
                                let mut rt = state.runtime.lock().unwrap();
                                if scalar_changed {
                                    // Preserve manual +dB boost when Windows stays pegged at 100%
                                    if !(sys.scalar >= 0.995
                                        && rt.preset.personal_master_fader > 0.75)
                                    {
                                        rt.preset.personal_master_fader =
                                            (sys.scalar * 0.75).clamp(0.0, 0.75);
                                    }
                                }
                                rt.preset.personal_master_mute = sys.muted;
                                let f = rt.preset.personal_master_fader;
                                let m = rt.preset.personal_master_mute;
                                rt.handle.send(EngineCommand::SetMasterFader {
                                    bus: BusId::Personal,
                                    fader: f,
                                });
                                rt.handle.send(EngineCommand::SetMasterMute {
                                    bus: BusId::Personal,
                                    muted: m,
                                });
                                rt.sessions_dirty = true;
                                rt.mark_preset_dirty();
                                (f, m)
                            };
                            let _ = app.emit(
                                "mixer://master-sync",
                                MasterSyncPayload {
                                    fader: new_fader,
                                    mute: new_mute,
                                },
                            );
                        }
                    } else {
                        last_sys_master = Some((sys.scalar, sys.muted));
                    }
                }
            }

            // 2. Sync Windows per-app audio sessions when dirty or periodically, and push live list to visible windows
            let session_interval = Duration::from_millis(if any_vis { 2500 } else { 4000 });
            let sync_payload = {
                let mut rt = state.runtime.lock().unwrap();
                let due = rt.sessions_dirty || last_session_sync.elapsed() >= session_interval;
                if due {
                    rt.sessions_dirty = false;
                    Some((
                        rt.routes.clone(),
                        rt.compute_session_targets(),
                        rt.channel_effective_outputs(),
                    ))
                } else {
                    None
                }
            };
            if let Some((routes, targets, ch_outputs)) = sync_payload {
                let mut sessions = enumerate_and_sync(&routes, Some(&targets));
                let newly_routed = {
                    let mut rt = state.runtime.lock().unwrap();
                    let auto = apply_smart_auto_routes(&mut rt, &mut sessions);
                    let rt_ref = &mut *rt;
                    sync_windows_app_endpoints(
                        &sessions,
                        &ch_outputs,
                        &mut rt_ref.applied_pid_devices,
                        &mut rt_ref.pid_heal_times,
                        false,
                    );
                    auto
                };
                if !newly_routed.is_empty() {
                    if main_vis {
                        if let Some(ref w) = main_win {
                            let summary: Vec<String> = newly_routed
                                .iter()
                                .map(|(name, ch)| format!("{name} → {}", ch.label().to_uppercase()))
                                .collect();
                            let _ = w.emit("mixer://auto-routed", summary);
                        }
                    }
                }
                if main_vis {
                    if let Some(ref w) = main_win {
                        let _ = w.emit("mixer://sessions", &sessions);
                    }
                }
                if overlay_vis {
                    if let Some(ref w) = overlay_win {
                        let _ = w.emit("mixer://sessions", &sessions);
                    }
                }
                last_session_sync = Instant::now();
            }

            // 3. Debounced auto-save of _last_session.json after fader/gain/pan/DSP tweaks
            let preset_to_save = {
                let mut rt = state.runtime.lock().unwrap();
                if rt.preset_dirty
                    && rt.last_preset_change.elapsed() >= Duration::from_millis(800)
                {
                    rt.preset_dirty = false;
                    Some(rt.preset.clone())
                } else {
                    None
                }
            };
            if let Some(p) = preset_to_save {
                save_last_session(&p);
            }

            // 4. Hot-plug recovery & external Windows audio device change auto-refresh
            if last_hotplug_check.elapsed() >= Duration::from_secs(3) {
                last_hotplug_check = Instant::now();
                let mut needs_rebuild = {
                    let rt = state.runtime.lock().unwrap();
                    rt.stream_meta.device_error.swap(false, Ordering::Relaxed)
                };
                let mut devices_changed = needs_rebuild;

                let eps = list_active_render_endpoints();
                let names: Vec<String> = eps.iter().map(|e| e.display_name.clone()).collect();
                let cur_default = eps
                    .iter()
                    .find(|e| e.is_default)
                    .map(|e| e.display_name.clone());
                let cur_sig = (names, cur_default.clone());

                let mut virtual_reconnect: Option<(
                    Option<String>,
                    Option<String>,
                    HashMap<String, ChannelId>,
                    ChannelSessionTargets,
                    [Option<String>; NUM_CHANNELS],
                )> = None;

                if let Some(prev_sig) = &last_render_sig {
                    if prev_sig != &cur_sig {
                        devices_changed = true;
                        let default_changed_externally = prev_sig.1 != cur_sig.1;
                        let (is_virt, is_native_virt) = {
                            let rt = state.runtime.lock().unwrap();
                            (
                                rt.preset.virtual_dsp_mode || rt.preset.native_virtual_speakers,
                                rt.preset.native_virtual_speakers,
                            )
                        };
                        if is_virt {
                            // Virtual speakers/cables finished attaching (e.g. shortly after Windows boot):
                            // refresh native sinks if needed, rebuild audio streams, and re-lock default sink & physical mic.
                            let mut rt = state.runtime.lock().unwrap();
                            if is_native_virt {
                                let discovered = discover_native_speaker_sinks();
                                if discovered.iter().any(|s| s.is_some())
                                    && discovered != rt.preset.channel_virtual_sinks
                                {
                                    rt.preset.channel_virtual_sinks = discovered;
                                    save_last_session(&rt.preset);
                                }
                            }
                            let primary_sink = rt.preset.channel_virtual_sinks[0]
                                .clone()
                                .filter(|s| cur_sig.0.iter().any(|n| n.eq_ignore_ascii_case(s)));
                            let phys_mic = rt.preset.channels[ChannelId::Mic.index()]
                                .input_device
                                .clone()
                                .filter(|d| !is_virtual_audio_device_name(d));
                            if primary_sink.is_some() {
                                needs_rebuild = true;
                                virtual_reconnect = Some((
                                    primary_sink,
                                    phys_mic,
                                    rt.routes.clone(),
                                    rt.compute_session_targets(),
                                    rt.channel_effective_outputs(),
                                ));
                            }
                        } else if default_changed_externally {
                            if let Some(new_def) = cur_default {
                                let mut rt = state.runtime.lock().unwrap();
                                if !rt.preset.virtual_dsp_mode
                                    && rt.preset.link_output_devices
                                    && !is_virtual_audio_device_name(&new_def)
                                    && rt.preset.personal_output_device.as_deref()
                                        != Some(new_def.as_str())
                                {
                                    rt.preset.personal_output_device = Some(new_def.clone());
                                    for ch_id in [
                                        ChannelId::Game,
                                        ChannelId::Chat,
                                        ChannelId::Media,
                                        ChannelId::Aux,
                                    ] {
                                        rt.preset.channels[ch_id.index()].output_device =
                                            Some(new_def.clone());
                                    }
                                    save_last_session(&rt.preset);
                                    needs_rebuild = true;
                                }
                            }
                        }
                    }
                }
                last_render_sig = Some(cur_sig);

                if let Some((primary_sink, phys_mic, routes, targets, ch_outputs)) =
                    virtual_reconnect
                {
                    if let Some(sink) = primary_sink.as_deref() {
                        let _ = set_system_default_render_device(sink);
                    }
                    if let Some(mic) = phys_mic.as_deref() {
                        let _ = set_system_default_capture_device(mic);
                    }
                    let sessions = enumerate_and_sync(&routes, Some(&targets));
                    let mut rt = state.runtime.lock().unwrap();
                    rt.master_sync_dirty = true;
                    rt.applied_pid_devices.clear();
                    let rt_ref = &mut *rt;
                    sync_windows_app_endpoints(
                        &sessions,
                        &ch_outputs,
                        &mut rt_ref.applied_pid_devices,
                        &mut rt_ref.pid_heal_times,
                        true,
                    );
                }

                if needs_rebuild {
                    state.rebuild_audio();
                }
                if devices_changed {
                    sys_master_mon.invalidate();
                    let _ = app.emit("mixer://devices-changed", ());
                    refresh_tray_ui(&app, None);
                }

                // Windows Sleep/Wake recovery: if Native Virtual Speakers are enabled but one or more
                // USB/IP loopback connections dropped (e.g. after S3 Sleep / Modern Standby), auto-reattach.
                let is_native_enabled = state.runtime.lock().unwrap().preset.native_virtual_speakers;
                if is_native_enabled
                    && !state.cleaned_up.load(Ordering::Relaxed)
                    && last_native_reattach.elapsed() >= Duration::from_secs(8)
                    && !native_reattach_busy.load(Ordering::Relaxed)
                {
                    let st = state.native_host.status();
                    let any_detached = !st.attached_mask.iter().all(|&b| b);
                    if any_detached && st.usbip_installed && st.is_elevated {
                        last_native_reattach = Instant::now();
                        native_reattach_busy.store(true, Ordering::Relaxed);
                        let busy_flag = Arc::clone(&native_reattach_busy);
                        let rec_app = app.clone();
                        std::thread::spawn(move || {
                            if let Some(st_ref) = rec_app.try_state::<AppState>() {
                                if !st_ref.cleaned_up.load(Ordering::Relaxed)
                                    && st_ref.runtime.lock().unwrap().preset.native_virtual_speakers
                                    && st_ref.native_host.attach_all().is_ok()
                                {
                                    let mut discovered = [None, None, None, None];
                                    for _ in 0..20 {
                                        discovered = discover_native_speaker_sinks();
                                        if discovered.iter().all(|s| s.is_some()) {
                                            break;
                                        }
                                        std::thread::sleep(Duration::from_millis(180));
                                    }
                                    let primary_sink = discovered.iter().flatten().next().cloned();
                                    let (phys_mic, routes, targets, ch_outputs) = {
                                        let mut rt = st_ref.runtime.lock().unwrap();
                                        if discovered.iter().any(|s| s.is_some()) {
                                            rt.preset.channel_virtual_sinks = discovered;
                                            save_last_session(&rt.preset);
                                        }
                                        (
                                            rt.preset.channels[ChannelId::Mic.index()]
                                                .input_device
                                                .clone()
                                                .filter(|d| !is_virtual_audio_device_name(d)),
                                            rt.routes.clone(),
                                            rt.compute_session_targets(),
                                            rt.channel_effective_outputs(),
                                        )
                                    };
                                    if let Some(sink) = primary_sink.as_deref() {
                                        let _ = set_system_default_render_device(sink);
                                        st_ref.runtime.lock().unwrap().master_sync_dirty = true;
                                    }
                                    if let Some(mic) = phys_mic.as_deref() {
                                        let _ = set_system_default_capture_device(mic);
                                    }
                                    let sessions = enumerate_and_sync(&routes, Some(&targets));
                                    {
                                        let mut rt = st_ref.runtime.lock().unwrap();
                                        rt.applied_pid_devices.clear();
                                        let rt_ref = &mut *rt;
                                        sync_windows_app_endpoints(
                                            &sessions,
                                            &ch_outputs,
                                            &mut rt_ref.applied_pid_devices,
                                            &mut rt_ref.pid_heal_times,
                                            true,
                                        );
                                    }
                                    st_ref.rebuild_audio();
                                    let _ = rec_app.emit("mixer://devices-changed", ());
                                    refresh_tray_ui(&rec_app, None);
                                }
                            }
                            busy_flag.store(false, Ordering::Relaxed);
                        });
                    }
                }
            }
        }
    });
}

/// Composite a high-contrast crimson badge with a white mute slash onto the bottom-right corner
/// of the app icon so muted mic state is visible at a glance in the Windows system tray.
fn make_muted_tray_icon(base: &Image<'_>) -> Image<'static> {
    let w = base.width();
    let h = base.height();
    let mut rgba = base.rgba().to_vec();
    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.71;
    let cy = hf * 0.71;
    let r_outer = wf.min(hf) * 0.29;
    let r_inner = r_outer * 0.80;

    for y in 0..h {
        for x in 0..w {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= r_outer {
                let idx = ((y * w + x) * 4) as usize;
                if idx + 3 >= rgba.len() {
                    continue;
                }
                if dist > r_inner {
                    // Crisp dark outline ring for contrast on both light and dark taskbars
                    rgba[idx] = 11;
                    rgba[idx + 1] = 14;
                    rgba[idx + 2] = 20;
                    rgba[idx + 3] = 255;
                } else {
                    // Diagonal white mute slash across the red circle
                    let on_slash = (dx - dy).abs() < (r_inner * 0.26)
                        && dx.abs() < (r_inner * 0.62)
                        && dy.abs() < (r_inner * 0.62);
                    if on_slash {
                        rgba[idx] = 255;
                        rgba[idx + 1] = 255;
                        rgba[idx + 2] = 255;
                        rgba[idx + 3] = 255;
                    } else {
                        rgba[idx] = 239;
                        rgba[idx + 1] = 68;
                        rgba[idx + 2] = 68;
                        rgba[idx + 3] = 255;
                    }
                }
            }
        }
    }
    Image::new_owned(rgba, w, h)
}

fn build_tray_menu(
    app: &AppHandle,
    mic_muted: bool,
) -> tauri::Result<Menu<tauri::Wry>> {
    let all_eps = list_active_render_endpoints();
    let presets = list_all_presets();
    let (eps, active_dev, active_preset) = if let Some(state) = app.try_state::<AppState>() {
        let mut rt = state.runtime.lock().unwrap();
        let hide_virt = rt.preset.virtual_dsp_mode || rt.preset.native_virtual_speakers;
        let filtered: Vec<_> = if hide_virt {
            all_eps
                .into_iter()
                .filter(|e| !is_virtual_audio_device_name(&e.display_name))
                .collect()
        } else {
            all_eps
        };
        rt.tray_dev_names = filtered.iter().map(|e| e.display_name.clone()).collect();
        rt.tray_preset_names = presets.iter().map(|p| p.name.clone()).collect();
        (
            filtered,
            rt.preset.personal_output_device.clone(),
            rt.preset.name.clone(),
        )
    } else {
        (all_eps, None, String::new())
    };

    let open_item = MenuItem::with_id(app, "tray_open", "Open AudioMix", true, None::<&str>)?;
    let mic_label = if mic_muted {
        "Unmute Microphone (MUTED)"
    } else {
        "Mute Microphone"
    };
    let mic_item = MenuItem::with_id(app, "tray_mic_mute", mic_label, true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;

    let mut dev_items: Vec<MenuItem<tauri::Wry>> = Vec::with_capacity(eps.len());
    for (i, ep) in eps.iter().enumerate() {
        let is_selected = active_dev
            .as_deref()
            .map(|d| d.eq_ignore_ascii_case(&ep.display_name))
            .unwrap_or(ep.is_default);
        let label = if is_selected {
            format!("✓ {}", ep.display_name)
        } else {
            format!("   {}", ep.display_name)
        };
        dev_items.push(MenuItem::with_id(
            app,
            format!("tray_dev::{i}"),
            label,
            true,
            None::<&str>,
        )?);
    }
    let dev_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = dev_items
        .iter()
        .map(|it| it as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
        .collect();
    let dev_submenu = Submenu::with_id_and_items(
        app,
        "tray_sub_devices",
        "Output Device",
        true,
        &dev_refs,
    )?;

    let mut preset_items: Vec<MenuItem<tauri::Wry>> = Vec::with_capacity(presets.len());
    for (i, p) in presets.iter().enumerate() {
        let is_selected = p.name.eq_ignore_ascii_case(&active_preset);
        let label = if is_selected {
            format!("✓ {}", p.name)
        } else {
            format!("   {}", p.name)
        };
        preset_items.push(MenuItem::with_id(
            app,
            format!("tray_preset::{i}"),
            label,
            true,
            None::<&str>,
        )?);
    }
    let preset_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = preset_items
        .iter()
        .map(|it| it as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
        .collect();
    let preset_submenu = Submenu::with_id_and_items(
        app,
        "tray_sub_presets",
        "Presets",
        true,
        &preset_refs,
    )?;

    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "tray_quit", "Quit AudioMix", true, None::<&str>)?;

    Menu::with_items(
        app,
        &[
            &open_item,
            &mic_item,
            &sep1,
            &dev_submenu,
            &preset_submenu,
            &sep2,
            &quit_item,
        ],
    )
}

fn refresh_tray_ui(app: &AppHandle, mic_muted_override: Option<bool>) {
    let Some(tray) = app.tray_by_id("audiomix-tray") else {
        return;
    };
    let mic_muted = mic_muted_override.unwrap_or_else(|| {
        if let Some(state) = app.try_state::<AppState>() {
            let mic_dev = state.runtime.lock().unwrap().preset.channels[ChannelId::Mic.index()]
                .input_device
                .clone();
            get_hardware_mic_status(mic_dev.as_deref()).muted
        } else {
            false
        }
    });

    if let Ok(menu) = build_tray_menu(app, mic_muted) {
        let _ = tray.set_menu(Some(menu));
    }
    if let Some(base_icon) = app.default_window_icon() {
        let icon = if mic_muted {
            make_muted_tray_icon(base_icon)
        } else {
            base_icon.clone().to_owned()
        };
        let _ = tray.set_icon(Some(icon));
    }
    let tip = if mic_muted {
        "AudioMix — MIC MUTED"
    } else {
        "AudioMix — Mic Live"
    };
    let _ = tray.set_tooltip(Some(tip));
}

fn capture_and_save_window_geometry(window: &tauri::Window) {
    if window.label() != "main" {
        return;
    }
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    if maximized {
        // Keep last normal bounds while updating maximized flag if possible
        if let Some(mut prev) = load_window_geometry() {
            prev.maximized = true;
            save_window_geometry(prev);
            return;
        }
    }
    if let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) {
        save_window_geometry(WindowGeometry {
            x: pos.x,
            y: pos.y,
            width: size.width,
            height: size.height,
            maximized,
        });
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized" || a == "--background");

    let Some(_instance_guard) = SingleInstanceGuard::acquire(!start_minimized) else {
        // Another instance of AudioMix is already running in the background
        return;
    };

    // Opt AudioMix out of Windows 11 EcoQoS background Efficiency Mode & timer throttling
    // while keeping normal process priority (only the 5 RT audio threads use MMCSS Pro Audio).
    audio_engine::rt_priority::disable_windows_eco_qos();

    let first_run = !has_saved_session();
    let force_native = std::env::args().any(|a| a == "--enable-native-speakers");
    let mut initial_preset = load_last_session();
    if (first_run || force_native)
        && !initial_preset.native_virtual_speakers
        && find_usbip_exe().is_some()
        && is_process_elevated()
    {
        // Fresh installation with usbip-win2 + elevated privileges: automatically enable all 4
        // built-in Native Virtual Speakers (GAME, CHAT, MEDIA, AUX) and target the user's active
        // physical playback device so every channel works with live 10-band EQ right out of the box!
        let eps = list_active_render_endpoints();
        let chosen_physical = eps
            .iter()
            .find(|e| e.is_default && !is_virtual_audio_device_name(&e.display_name))
            .or_else(|| {
                eps.iter()
                    .find(|e| !is_virtual_audio_device_name(&e.display_name))
            })
            .map(|e| e.display_name.clone());
        if let Some(phys) = chosen_physical {
            initial_preset.personal_output_device = Some(phys.clone());
            for ch_idx in 0..4 {
                initial_preset.channels[ch_idx].output_device = Some(phys.clone());
            }
            initial_preset.native_virtual_speakers = true;
            initial_preset.virtual_dsp_mode = true;
            save_last_session(&initial_preset);
        }
    }
    let auto_attach_native = initial_preset.native_virtual_speakers;
    let initial_hotkeys = collect_all_hotkeys(&initial_preset);
    let initial_push_to = initial_preset.push_to.clone();
    let native_host = Arc::new(NativeVirtualAudioHost::new(USBIP_DEFAULT_PORT));
    let (supervisor, stream_meta, handle, meter_rx, tap_rx) =
        AudioSupervisor::spawn(&initial_preset, Arc::clone(&native_host));

    let mut routes = HashMap::new();
    for r in &initial_preset.app_routes {
        routes.insert(r.process_name.to_ascii_lowercase(), r.channel);
    }

    let runtime = Arc::new(Mutex::new(MixerRuntime {
        preset: initial_preset,
        handle,
        supervisor,
        stream_meta,
        routes,
        applied_pid_devices: HashMap::new(),
        pid_heal_times: HashMap::new(),
        tray_dev_names: Vec::new(),
        tray_preset_names: Vec::new(),
        selected_channel: ChannelId::Game,
        duck_media_gain: 1.0,
        duck_game_gain: 1.0,
        mini_pinned: false,
        overlay_opened_at: Instant::now(),
        sessions_dirty: true,
        mic_vol_dirty: false,
        master_sync_dirty: true,
        preset_dirty: false,
        last_preset_change: Instant::now(),
    }));
    let meter_rx = Arc::new(Mutex::new(meter_rx));
    let tap_rx = Arc::new(Mutex::new(tap_rx));

    tauri::Builder::default()
        .manage(AppState {
            runtime,
            meter_rx,
            tap_rx,
            native_host,
            hotkey_mgr: Mutex::new(None),
            push_to_mgr: Mutex::new(None),
            rebuild_lock: Mutex::new(()),
            mic_mute_lock: Mutex::new(()),
            last_synced_mic_muted: AtomicU8::new(0),
            cleaned_up: AtomicBool::new(false),
            osd_seq: Arc::new(AtomicU64::new(0)),
        })
        .setup(move |app| {
            // Restore remembered window size & position before showing (or hide if `--minimized`)
            if let Some(win) = app.get_webview_window("main") {
                if let Some(g) = load_window_geometry() {
                    let _ = win.set_size(PhysicalSize::new(g.width, g.height));
                    let _ = win.set_position(PhysicalPosition::new(g.x, g.y));
                    if g.maximized && !start_minimized {
                        let _ = win.maximize();
                    }
                }
                if start_minimized {
                    let _ = win.hide();
                }
            }

            // Pre-create the dedicated hidden frameless Game Bar HUD overlay and OSD toast windows
            // so hotkeys pop them open instantaneously without mutating the main window.
            let _ = ensure_overlay_window(app.handle());
            let _ = ensure_osd_window(app.handle());

            // Determine initial hardware mic mute state and align physical Alias red-"X" LED
            let initial_mic_muted = if let Some(state) = app.try_state::<AppState>() {
                let (mic_dev, virt_mode) = {
                    let rt = state.runtime.lock().unwrap();
                    (
                        rt.preset.channels[ChannelId::Mic.index()]
                            .input_device
                            .clone(),
                        rt.preset.virtual_dsp_mode,
                    )
                };
                if virt_mode {
                    if let Some(d) = mic_dev
                        .as_deref()
                        .filter(|d| !is_virtual_audio_device_name(d))
                    {
                        let _ = set_system_default_capture_device(d);
                    }
                }
                let init_status = get_hardware_mic_status(mic_dev.as_deref());
                state
                    .last_synced_mic_muted
                    .store(if init_status.muted { 2 } else { 1 }, Ordering::Release);
                {
                    let mut rt = state.runtime.lock().unwrap();
                    rt.preset.channels[ChannelId::Mic.index()].stream_mute = init_status.muted;
                    rt.handle.send(EngineCommand::SetBusMute {
                        ch: ChannelId::Mic,
                        bus: BusId::Stream,
                        muted: init_status.muted,
                    });
                }
                if init_status.available
                    && init_status.device_name.to_ascii_lowercase().contains("alias")
                {
                    let _ = set_alias_hardware_mute(init_status.muted);
                }
                init_status.muted
            } else {
                false
            };

            // Build Windows System Tray icon & dynamic context menu (Output Device + Presets submenus)
            let menu = build_tray_menu(app.handle(), initial_mic_muted)?;

            let mut tray_builder = TrayIconBuilder::with_id("audiomix-tray")
                .menu(&menu)
                .tooltip(if initial_mic_muted {
                    "AudioMix — MIC MUTED"
                } else {
                    "AudioMix — Mic Live"
                })
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    let id = event.id.as_ref();
                    if id == "tray_open" {
                        show_main_window(app);
                    } else if id == "tray_mic_mute" {
                        if let Some(state) = app.try_state::<AppState>() {
                            let _mute_guard = state.mic_mute_lock.lock().unwrap();
                            let mic_dev = {
                                let rt = state.runtime.lock().unwrap();
                                rt.preset.channels[ChannelId::Mic.index()]
                                    .input_device
                                    .clone()
                            };
                            let current = get_hardware_mic_status(mic_dev.as_deref());
                            if let Ok(updated) =
                                set_hardware_mic_mute(mic_dev.as_deref(), !current.muted)
                            {
                                state.last_synced_mic_muted.store(
                                    if updated.muted { 2 } else { 1 },
                                    Ordering::Release,
                                );
                                {
                                    let mut rt = state.runtime.lock().unwrap();
                                    rt.preset.channels[ChannelId::Mic.index()].stream_mute =
                                        updated.muted;
                                    rt.handle.send(EngineCommand::SetBusMute {
                                        ch: ChannelId::Mic,
                                        bus: BusId::Stream,
                                        muted: updated.muted,
                                    });
                                }
                                let muted_flag = updated.muted;
                                let _ = app.emit("mixer://mic-hw-status", updated);
                                refresh_tray_ui(app, Some(muted_flag));
                            }
                        }
                    } else if let Some(idx_str) = id.strip_prefix("tray_dev::") {
                        if let (Ok(idx), Some(state)) =
                            (idx_str.parse::<usize>(), app.try_state::<AppState>())
                        {
                            let chosen = {
                                let rt = state.runtime.lock().unwrap();
                                rt.tray_dev_names.get(idx).cloned()
                            };
                            if let Some(dev_name) = chosen {
                                let (is_virt, routes, targets, ch_outputs) = {
                                    let mut rt = state.runtime.lock().unwrap();
                                    if (rt.preset.virtual_dsp_mode
                                        || rt.preset.native_virtual_speakers)
                                        && is_virtual_audio_device_name(&dev_name)
                                    {
                                        return;
                                    }
                                    rt.preset.link_output_devices = true;
                                    rt.preset.personal_output_device = Some(dev_name.clone());
                                    for ch_id in [
                                        ChannelId::Game,
                                        ChannelId::Chat,
                                        ChannelId::Media,
                                        ChannelId::Aux,
                                    ] {
                                        rt.preset.channels[ch_id.index()].output_device =
                                            Some(dev_name.clone());
                                    }
                                    save_last_session(&rt.preset);
                                    (
                                        rt.preset.virtual_dsp_mode
                                            || rt.preset.native_virtual_speakers,
                                        rt.routes.clone(),
                                        rt.compute_session_targets(),
                                        rt.channel_effective_outputs(),
                                    )
                                };
                                if !is_virt {
                                    let _ = set_system_default_render_device(&dev_name);
                                }
                                let sessions = enumerate_and_sync(&routes, Some(&targets));
                                {
                                    let mut rt = state.runtime.lock().unwrap();
                                    let rt_ref = &mut *rt;
                                    sync_windows_app_endpoints(
                                        &sessions,
                                        &ch_outputs,
                                        &mut rt_ref.applied_pid_devices,
                                        &mut rt_ref.pid_heal_times,
                                        true,
                                    );
                                }
                                state.rebuild_audio();
                                let _ = app.emit("mixer://devices-changed", ());
                                refresh_tray_ui(app, None);
                            }
                        }
                    } else if let Some(idx_str) = id.strip_prefix("tray_preset::") {
                        if let (Ok(idx), Some(state)) =
                            (idx_str.parse::<usize>(), app.try_state::<AppState>())
                        {
                            let chosen = {
                                let rt = state.runtime.lock().unwrap();
                                rt.tray_preset_names.get(idx).cloned()
                            };
                            if let Some(preset_name) = chosen {
                                if let Ok(updated) = apply_preset_by_name(&state, &preset_name) {
                                    let _ = app.emit("mixer://preset-changed", updated);
                                    refresh_tray_ui(app, None);
                                }
                            }
                        }
                    } else if id == "tray_quit" {
                        cleanup_on_exit(app);
                        app.exit(0);
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                let start_icon = if initial_mic_muted {
                    make_muted_tray_icon(icon)
                } else {
                    icon.clone().to_owned()
                };
                tray_builder = tray_builder.icon(start_icon);
            }
            let _ = tray_builder.build(app)?;

            // On Windows 11 cold boot (`--minimized`), `HKCU\...\Run` often executes before
            // `explorer.exe`'s system tray is fully settled, causing early `NIM_ADD` icons to disappear.
            // Re-assert tray visibility on the main thread after shell startup settles.
            if start_minimized {
                let boot_app = app.handle().clone();
                std::thread::spawn(move || {
                    for delay_secs in [4u64, 10u64] {
                        std::thread::sleep(Duration::from_secs(delay_secs));
                        let handle_inner = boot_app.clone();
                        let _ = boot_app.run_on_main_thread(move || {
                            if let Some(tray) = handle_inner.tray_by_id("audiomix-tray") {
                                let _ = tray.set_visible(false);
                                let _ = tray.set_visible(true);
                            }
                            refresh_tray_ui(&handle_inner, None);
                        });
                    }
                });
            }

            // If Native Virtual Speakers were enabled in the previous session, auto-attach them on boot!
            if auto_attach_native {
                let native_app = app.handle().clone();
                std::thread::spawn(move || {
                    if let Some(state) = native_app.try_state::<AppState>() {
                        if state.native_host.attach_all().is_ok() {
                            let mut discovered = [None, None, None, None];
                            for _ in 0..20 {
                                discovered = discover_native_speaker_sinks();
                                if discovered.iter().all(|s| s.is_some()) {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(180));
                            }
                            let primary_sink = discovered.iter().flatten().next().cloned();
                            let (phys_mic, routes, targets, ch_outputs) = {
                                let mut rt = state.runtime.lock().unwrap();
                                if discovered.iter().any(|s| s.is_some()) {
                                    rt.preset.channel_virtual_sinks = discovered;
                                    save_last_session(&rt.preset);
                                }
                                (
                                    rt.preset.channels[ChannelId::Mic.index()]
                                        .input_device
                                        .clone()
                                        .filter(|d| !is_virtual_audio_device_name(d)),
                                    rt.routes.clone(),
                                    rt.compute_session_targets(),
                                    rt.channel_effective_outputs(),
                                )
                            };
                            if let Some(sink) = primary_sink.as_deref() {
                                let _ = set_system_default_render_device(sink);
                                state.runtime.lock().unwrap().master_sync_dirty = true;
                            }
                            if let Some(mic) = phys_mic.as_deref() {
                                let _ = set_system_default_capture_device(mic);
                            }
                            let sessions = enumerate_and_sync(&routes, Some(&targets));
                            {
                                let mut rt = state.runtime.lock().unwrap();
                                rt.applied_pid_devices.clear();
                                let rt_ref = &mut *rt;
                                sync_windows_app_endpoints(
                                    &sessions,
                                    &ch_outputs,
                                    &mut rt_ref.applied_pid_devices,
                                    &mut rt_ref.pid_heal_times,
                                    true,
                                );
                            }
                            state.rebuild_audio();
                            let _ = native_app.emit("mixer://devices-changed", ());
                            refresh_tray_ui(&native_app, None);
                        }
                    }
                });
            }

            spawn_telemetry_and_session_worker(app.handle().clone());
            let hotkey_app = app.handle().clone();
            let mgr = GlobalHotkeyManager::spawn(initial_hotkeys, move |action| match action {
                HotkeyAction::Overlay => {
                    toggle_quick_overlay(&hotkey_app);
                }
                HotkeyAction::MicMute => {
                    let app_h = hotkey_app.clone();
                    std::thread::spawn(move || {
                        let Some(state) = app_h.try_state::<AppState>() else {
                            return;
                        };
                        let _mute_guard = state.mic_mute_lock.lock().unwrap();
                        let mic_dev = {
                            let rt = state.runtime.lock().unwrap();
                            rt.preset.channels[ChannelId::Mic.index()]
                                .input_device
                                .clone()
                        };
                        let current = get_hardware_mic_status(mic_dev.as_deref());
                        if let Ok(updated) =
                            set_hardware_mic_mute(mic_dev.as_deref(), !current.muted)
                        {
                            state.last_synced_mic_muted.store(
                                if updated.muted { 2 } else { 1 },
                                Ordering::Release,
                            );
                            {
                                let mut rt = state.runtime.lock().unwrap();
                                rt.preset.channels[ChannelId::Mic.index()].stream_mute =
                                    updated.muted;
                                rt.handle.send(EngineCommand::SetBusMute {
                                    ch: ChannelId::Mic,
                                    bus: BusId::Stream,
                                    muted: updated.muted,
                                });
                            }
                            let muted_flag = updated.muted;
                            let dev_label = updated.device_name.clone();
                            play_chime_if_enabled(
                                &state,
                                if muted_flag {
                                    ChimeKind::MuteOn
                                } else {
                                    ChimeKind::MuteOff
                                },
                            );
                            show_osd_toast(
                                &app_h,
                                &state,
                                if muted_flag { "Mic Muted" } else { "Mic Live" },
                                &dev_label,
                                if muted_flag { "#f43f5e" } else { "#34d399" },
                                if muted_flag { "mic_off" } else { "mic_on" },
                                false,
                            );
                            let _ = app_h.emit("mixer://mic-hw-status", updated);
                            refresh_tray_ui(&app_h, Some(muted_flag));
                        }
                    });
                }
                HotkeyAction::MasterMute => {
                    if let Some(state) = hotkey_app.try_state::<AppState>() {
                        let (fader, new_mute) = {
                            let mut rt = state.runtime.lock().unwrap();
                            let next = !rt.preset.personal_master_mute;
                            rt.preset.personal_master_mute = next;
                            rt.sessions_dirty = true;
                            rt.master_sync_dirty = true;
                            rt.mark_preset_dirty();
                            rt.handle.send(EngineCommand::SetMasterMute {
                                bus: BusId::Personal,
                                muted: next,
                            });
                            (rt.preset.personal_master_fader, next)
                        };
                        play_chime_if_enabled(
                            &state,
                            if new_mute {
                                ChimeKind::MuteOn
                            } else {
                                ChimeKind::MuteOff
                            },
                        );
                        show_osd_toast(
                            &hotkey_app,
                            &state,
                            if new_mute {
                                "Master Muted"
                            } else {
                                "Master Unmuted"
                            },
                            "Personal Mix Output",
                            if new_mute { "#f43f5e" } else { "#38bdf8" },
                            if new_mute { "vol_off" } else { "vol_on" },
                            false,
                        );
                        let _ = hotkey_app.emit(
                            "mixer://master-sync",
                            MasterSyncPayload {
                                fader,
                                mute: new_mute,
                            },
                        );
                    }
                }
                HotkeyAction::ChatMixGame | HotkeyAction::ChatMixChat => {
                    if let Some(state) = hotkey_app.try_state::<AppState>() {
                        let delta = if action == HotkeyAction::ChatMixGame {
                            -0.15_f32
                        } else {
                            0.15_f32
                        };
                        let next_cm = {
                            let mut rt = state.runtime.lock().unwrap();
                            let v = (rt.preset.chatmix + delta).clamp(-1.0, 1.0);
                            // Snap near center so nudging back lands cleanly on 50/50
                            let snapped = if v.abs() < 0.06 { 0.0 } else { v };
                            rt.preset.chatmix = snapped;
                            rt.sessions_dirty = true;
                            rt.mark_preset_dirty();
                            rt.handle.send(EngineCommand::SetChatMix { value: snapped });
                            snapped
                        };
                        let game_pct = ((1.0 - next_cm) * 50.0).round() as i32;
                        let chat_pct = 100 - game_pct;
                        play_chime_if_enabled(&state, ChimeKind::Tick);
                        show_osd_toast(
                            &hotkey_app,
                            &state,
                            "ChatMix Balance",
                            &format!("{game_pct}% Game · {chat_pct}% Chat"),
                            "#38bdf8",
                            "chatmix",
                            false,
                        );
                        let _ = hotkey_app.emit("mixer://chatmix-sync", next_cm);
                    }
                }
                HotkeyAction::OutputSwitch => {
                    let app_h = hotkey_app.clone();
                    std::thread::spawn(move || {
                        let Some(state) = app_h.try_state::<AppState>() else {
                            return;
                        };
                        if let Ok(updated) = perform_quick_output_toggle(&app_h, &state) {
                            // Use silent state-sync instead of preset-changed so switching outputs
                            // doesn't pop a misleading "Loaded preset" toast.
                            emit_state_sync(&app_h, &updated, None);
                        }
                    });
                }
            });
            if let Some(state) = app.try_state::<AppState>() {
                *state.hotkey_mgr.lock().unwrap() = Some(mgr);
            }

            // Global Push-to-Mute / Push-to-Talk hold monitor (zero-hook, Condvar-idle when Off)
            let ptt_app = app.handle().clone();
            let pre_hold_mic_muted = Arc::new(AtomicBool::new(false));
            if initial_push_to.mode == PushToMode::PushToTalk
                && !parse_push_to_vks(&initial_push_to.key)
                    .unwrap_or_default()
                    .is_empty()
            {
                if let Some(state) = app.try_state::<AppState>() {
                    apply_mic_hardware_mute_state(app.handle(), &state, true);
                }
            }
            let ptt_mgr = PushToManager::spawn(&initial_push_to, move |mode, held| {
                let Some(state) = ptt_app.try_state::<AppState>() else {
                    return;
                };
                match mode {
                    PushToMode::Off => {}
                    PushToMode::PushToMute => {
                        if held {
                            let mic_dev = {
                                let rt = state.runtime.lock().unwrap();
                                rt.preset.channels[ChannelId::Mic.index()]
                                    .input_device
                                    .clone()
                            };
                            let was_muted = get_hardware_mic_status(mic_dev.as_deref()).muted;
                            pre_hold_mic_muted.store(was_muted, Ordering::Relaxed);
                            if !was_muted {
                                apply_mic_hardware_mute_state(&ptt_app, &state, true);
                                play_chime_if_enabled(&state, ChimeKind::MuteOn);
                                show_osd_toast(
                                    &ptt_app,
                                    &state,
                                    "Push-to-Mute",
                                    "Microphone Muted (Hold)",
                                    "#f43f5e",
                                    "mic_off",
                                    false,
                                );
                            }
                        } else {
                            let was_muted = pre_hold_mic_muted.load(Ordering::Relaxed);
                            if !was_muted {
                                apply_mic_hardware_mute_state(&ptt_app, &state, false);
                                play_chime_if_enabled(&state, ChimeKind::MuteOff);
                                show_osd_toast(
                                    &ptt_app,
                                    &state,
                                    "Mic Live",
                                    "Push-to-Mute Released",
                                    "#34d399",
                                    "mic_on",
                                    false,
                                );
                            }
                        }
                    }
                    PushToMode::PushToTalk => {
                        apply_mic_hardware_mute_state(&ptt_app, &state, !held);
                        play_chime_if_enabled(
                            &state,
                            if held {
                                ChimeKind::MuteOff
                            } else {
                                ChimeKind::MuteOn
                            },
                        );
                        show_osd_toast(
                            &ptt_app,
                            &state,
                            if held { "Push-to-Talk · Live" } else { "Push-to-Talk · Muted" },
                            if held { "Transmitting voice" } else { "Microphone muted" },
                            if held { "#34d399" } else { "#f43f5e" },
                            if held { "mic_on" } else { "mic_off" },
                            false,
                        );
                    }
                }
            });
            if let Some(state) = app.try_state::<AppState>() {
                *state.push_to_mgr.lock().unwrap() = Some(ptt_mgr);
            }
            let focus_handle = app.handle().clone();
            spawn_focus_listener(move || {
                show_main_window(&focus_handle);
            });
            let alias_handle = app.handle().clone();
            let alias_reconn_handle = app.handle().clone();
            spawn_alias_mute_listener_with_reconnect(
                move |muted| {
                    let Some(state) = alias_handle.try_state::<AppState>() else {
                        return;
                    };
                    let _mute_guard = state.mic_mute_lock.lock().unwrap();
                    let mic_dev = {
                        let rt = state.runtime.lock().unwrap();
                        rt.preset.channels[ChannelId::Mic.index()]
                            .input_device
                            .clone()
                    };
                    if let Ok(updated) = set_windows_mic_mute_only(mic_dev.as_deref(), muted) {
                        let muted_flag = updated.muted;
                        state
                            .last_synced_mic_muted
                            .store(if muted_flag { 2 } else { 1 }, Ordering::Release);
                        {
                            let mut rt = state.runtime.lock().unwrap();
                            rt.preset.channels[ChannelId::Mic.index()].stream_mute = muted_flag;
                            rt.handle.send(EngineCommand::SetBusMute {
                                ch: ChannelId::Mic,
                                bus: BusId::Stream,
                                muted: muted_flag,
                            });
                        }
                        let dev_label = updated.device_name.clone();
                        play_chime_if_enabled(
                            &state,
                            if muted_flag {
                                ChimeKind::MuteOn
                            } else {
                                ChimeKind::MuteOff
                            },
                        );
                        show_osd_toast(
                            &alias_handle,
                            &state,
                            if muted_flag { "Mic Muted" } else { "Mic Live" },
                            &dev_label,
                            if muted_flag { "#f43f5e" } else { "#34d399" },
                            if muted_flag { "mic_off" } else { "mic_on" },
                            false,
                        );
                        let _ = alias_handle.emit("mixer://mic-hw-status", updated);
                        refresh_tray_ui(&alias_handle, Some(muted_flag));
                    }
                },
                move || {
                    // Alias USB mic reconnected (sleep/wake or replug): re-align physical LED with Windows mute
                    let Some(state) = alias_reconn_handle.try_state::<AppState>() else {
                        return;
                    };
                    let _mute_guard = state.mic_mute_lock.lock().unwrap();
                    let mic_dev = {
                        let rt = state.runtime.lock().unwrap();
                        rt.preset.channels[ChannelId::Mic.index()]
                            .input_device
                            .clone()
                    };
                    let status = get_hardware_mic_status(mic_dev.as_deref());
                    state
                        .last_synced_mic_muted
                        .store(if status.muted { 2 } else { 1 }, Ordering::Release);
                    if status.available
                        && status.device_name.to_ascii_lowercase().contains("alias")
                    {
                        let _ = set_alias_hardware_mute(status.muted);
                    }
                    {
                        let mut rt = state.runtime.lock().unwrap();
                        rt.preset.channels[ChannelId::Mic.index()].stream_mute = status.muted;
                        rt.handle.send(EngineCommand::SetBusMute {
                            ch: ChannelId::Mic,
                            bus: BusId::Stream,
                            muted: status.muted,
                        });
                    }
                    let muted_flag = status.muted;
                    let _ = alias_reconn_handle.emit("mixer://mic-hw-status", status);
                    refresh_tray_ui(&alias_reconn_handle, Some(muted_flag));
                },
            );
            Ok(())
        })
        .on_window_event(|window, event| {
            let label = window.label();
            let is_overlay = label == "overlay";
            let is_aux_win = is_overlay || label == "osd";
            match event {
                // Clicking window Close (X) saves main window geometry and hides to tray
                WindowEvent::CloseRequested { api, .. } => {
                    if !is_aux_win {
                        capture_and_save_window_geometry(window);
                    }
                    api.prevent_close();
                    let _ = window.hide();
                }
                WindowEvent::Moved(_) => {
                    if !is_aux_win {
                        capture_and_save_window_geometry(window);
                    }
                }
                WindowEvent::Resized(_) => {
                    if !is_aux_win {
                        capture_and_save_window_geometry(window);
                        let is_max = window.is_maximized().unwrap_or(false);
                        let _ = window.emit("mixer://window-maximized", is_max);
                    }
                }
                WindowEvent::Focused(false) if is_overlay => {
                    // Game Bar HUD behavior: when unpinned, clicking back into your game/app
                    // automatically dismisses the overlay cleanly to the tray!
                    if let Some(state) = window.app_handle().try_state::<AppState>() {
                        let should_hide = {
                            let rt = state.runtime.lock().unwrap();
                            !rt.mini_pinned
                                && rt.overlay_opened_at.elapsed() >= Duration::from_millis(280)
                        };
                        if should_hide {
                            let _ = window.hide();
                        }
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_mixer_state,
            list_audio_devices,
            list_app_sessions,
            set_app_route,
            set_auto_route,
            clear_auto_route_ignored,
            set_app_trim,
            set_app_hidden,
            set_show_test_gen,
            set_virtual_dsp_mode,
            set_native_virtual_speakers,
            open_usbip_download_page,
            launch_usbip_installer,
            set_selected_channel,
            set_channel_input_gain,
            set_channel_fader,
            set_channel_mute,
            get_mic_hardware_status,
            set_mic_hardware_mute,
            set_channel_pan,
            set_channel_solo,
            set_master_fader,
            set_master_mute,
            set_chatmix,
            set_streamer_mode,
            set_eq_enabled,
            set_eq_band,
            set_eq_bands,
            toggle_eq_ab,
            set_gate,
            set_compressor,
            set_limiter,
            set_denoise,
            set_enhancer,
            set_spatial,
            set_leveler,
            set_mic_sidetone_gain,
            control_mic_test,
            set_chime_config,
            preview_chime,
            set_osd_config,
            preview_osd_toast,
            set_ducking,
            set_test_signal,
            get_mini_pinned,
            set_mini_mode,
            dismiss_mini_overlay,
            start_overlay_drag,
            window_start_drag,
            window_minimize,
            window_toggle_maximize,
            window_is_maximized,
            window_close,
            set_overlay_hotkey,
            set_extra_hotkey,
            set_hotkey_recording,
            poll_hotkey_capture,
            set_push_to,
            set_quick_outputs,
            toggle_quick_output,
            set_always_on_top,
            export_full_backup,
            import_full_backup,
            set_channel_input_device,
            set_channel_output_device,
            set_link_output_devices,
            set_output_device,
            list_presets,
            apply_preset,
            save_preset,
            delete_preset,
            export_preset_json,
            import_preset_json,
            preview_steelseries_sonar,
            import_steelseries_sonar,
            list_sonar_channel_presets,
            apply_sonar_channel_preset,
            get_app_version,
            check_for_updates,
            download_and_run_update,
            open_releases_page,
            pick_json_file,
            save_export_file,
            reveal_in_explorer,
            get_autostart_enabled,
            set_autostart,
            install_boot_task,
            uninstall_audiomix,
        ])
        .build(tauri::generate_context!())
        .expect("error while building AudioMix")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                cleanup_on_exit(app_handle);
            }
        });
}
