mod audio_host;
mod autostart;
mod presets;
mod sonar_import;

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use audio_engine::alias_hid::{set_alias_hardware_mute, spawn_alias_mute_listener};
use audio_engine::dsp::smoother::{chatmix_gains, db_to_linear, fader_to_linear};
use audio_engine::mic_endpoint::{
    get_hardware_mic_status, set_hardware_mic_mute, set_hardware_mic_volume,
    set_windows_mic_mute_only, HardwareMicStatus,
};
use audio_engine::policy_config::{
    list_active_render_endpoints, set_process_render_device, set_system_default_render_device,
};
use audio_engine::protocol::{
    AppRouteEntry, BusId, ChannelId, CompressorConfig, DenoiseConfig, EngineCommand, EqBandConfig,
    GateConfig, LimiterConfig, MeterFrame, MixerPreset, TestSignalType, NUM_CHANNELS,
};
use audio_engine::wasapi_sessions::{
    enumerate_and_sync, AppAudioSession, ChannelSessionTargets, SessionKind, WindowsMeterSampler,
    WindowsPeakSnapshot,
};
use audio_engine::{would_create_feedback_loop, EngineHandle};
use ringbuf::traits::Consumer;
use ringbuf::HeapCons;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

use crate::audio_host::{enumerate_devices, AudioDeviceList, AudioSupervisor, StreamMeta};
use crate::autostart::{
    is_autostart_enabled, set_autostart_enabled, spawn_focus_listener, SingleInstanceGuard,
};
use crate::presets::{
    delete_user_preset, list_all_presets, load_last_session, load_preset_by_name,
    save_last_session, save_user_preset, PresetSummary,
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
    sessions_dirty: bool,
    mic_vol_dirty: bool,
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
        let master_lin = if self.preset.personal_master_mute {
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
            let cm = match ch.id {
                ChannelId::Game => game_cm,
                ChannelId::Chat => chat_cm,
                _ => 1.0,
            };
            let solo_blocked = any_solo && !ch.solo;
            let muted = ch.personal_mute || self.preset.personal_master_mute || solo_blocked;
            // Clamp per-channel gain (fader * input_gain) to 0.0..=1.0 BEFORE applying ChatMix
            // and Master Bus so boosting a channel to +12 dB never prevents Master or ChatMix
            // from attenuating it smoothly across the full 0..100% range.
            let in_gain = db_to_linear(ch.input_gain_db.clamp(-24.0, 24.0));
            let ch_lin = (fader_to_linear(ch.personal_fader) * in_gain).clamp(0.0, 1.0);
            let lin = (ch_lin * cm * master_lin).clamp(0.0, 1.0);
            gains[idx] = lin;
            mutes[idx] = muted;

            // Balance taper for Windows IChannelAudioVolume so center (0.0) stays 1.0 / 1.0
            let pan = ch.pan.clamp(-1.0, 1.0);
            pans_l[idx] = if pan > 0.0 { (1.0 - pan).clamp(0.0, 1.0) } else { 1.0 };
            pans_r[idx] = if pan < 0.0 { (1.0 + pan).clamp(0.0, 1.0) } else { 1.0 };
        }

        ChannelSessionTargets {
            gains,
            mutes,
            pans_l,
            pans_r,
            master_gain: master_lin,
            master_mute: self.preset.personal_master_mute,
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
}

impl AppState {
    fn rebuild_audio(&self) {
        let rebuilt = {
            let rt = self.runtime.lock().unwrap();
            rt.supervisor.rebuild(&rt.preset)
        };
        if let Ok((new_meta, new_handle, new_meter_rx)) = rebuilt {
            {
                let mut rx_guard = self.meter_rx.lock().unwrap();
                *rx_guard = new_meter_rx;
            }
            {
                let mut rt = self.runtime.lock().unwrap();
                rt.stream_meta = new_meta;
                rt.handle = new_handle;
            }
        }
    }
}

#[tauri::command]
fn get_mixer_state(state: State<'_, AppState>) -> MixerPreset {
    state.runtime.lock().unwrap().preset.clone()
}

#[tauri::command]
fn list_audio_devices(state: State<'_, AppState>) -> AudioDeviceList {
    let (inputs, outputs) = enumerate_devices();
    let rt = state.runtime.lock().unwrap();
    AudioDeviceList {
        inputs,
        outputs,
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

/// Route Windows audio sessions (per-PID) to their assigned channel's chosen playback device.
/// Only invokes COM `SetPersistedDefaultAudioEndpoint` when a PID's desired device actually changed.
fn sync_windows_app_endpoints(
    sessions: &[AppAudioSession],
    channel_outputs: &[Option<String>; NUM_CHANNELS],
    cache: &mut HashMap<u32, Option<String>>,
    force_all_assigned: bool,
) {
    for s in sessions {
        if s.kind != SessionKind::Playback {
            continue;
        }
        let Some(ch) = s.assigned_channel else {
            continue;
        };
        let target_dev = &channel_outputs[ch.index()];
        for &pid in &s.all_pids {
            if pid == 0 {
                continue;
            }
            let needs_update =
                force_all_assigned || cache.get(&pid).map(|prev| prev != target_dev).unwrap_or(true);
            if needs_update {
                if set_process_render_device(pid, target_dev.as_deref()).is_ok() {
                    cache.insert(pid, target_dev.clone());
                }
            }
        }
    }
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
        if let Some(ch) = channel {
            rt.preset.app_routes.push(AppRouteEntry {
                process_name: process_name.clone(),
                channel: ch,
            });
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
fn set_channel_fader(state: State<'_, AppState>, channel: ChannelId, bus: BusId, fader: f32) {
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
    state: State<'_, AppState>,
    muted: bool,
) -> Result<HardwareMicStatus, String> {
    let mic_dev = {
        let mut rt = state.runtime.lock().unwrap();
        // Also mute/unmute the Mic Stream bus so Stream Mix mirrors the hardware mic state
        rt.preset.channels[ChannelId::Mic.index()].stream_mute = muted;
        rt.handle.send(EngineCommand::SetBusMute {
            ch: ChannelId::Mic,
            bus: BusId::Stream,
            muted,
        });
        rt.preset.channels[ChannelId::Mic.index()]
            .input_device
            .clone()
    };
    set_hardware_mic_mute(mic_dev.as_deref(), muted)
}

#[tauri::command]
fn set_channel_mute(state: State<'_, AppState>, channel: ChannelId, bus: BusId, muted: bool) {
    let rebuild_mic_capture = {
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
        channel == ChannelId::Mic && bus == BusId::Personal && !rt.preset.streamer_mode
    };
    if rebuild_mic_capture {
        state.rebuild_audio();
    }
}

#[tauri::command]
fn set_channel_pan(state: State<'_, AppState>, channel: ChannelId, pan: f32) {
    let mut rt = state.runtime.lock().unwrap();
    let clamped = pan.clamp(-1.0, 1.0);
    rt.preset.channels[channel.index()].pan = clamped;
    rt.sessions_dirty = true;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetPan {
        ch: channel,
        pan: clamped,
    });
}

#[tauri::command]
fn set_channel_solo(state: State<'_, AppState>, channel: ChannelId, solo: bool) {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.channels[channel.index()].solo = solo;
    rt.sessions_dirty = true;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetSolo { ch: channel, solo });
}

#[tauri::command]
fn set_master_fader(state: State<'_, AppState>, bus: BusId, fader: f32) {
    let mut rt = state.runtime.lock().unwrap();
    let clamped = fader.clamp(0.0, 1.0);
    match bus {
        BusId::Personal => {
            rt.preset.personal_master_fader = clamped;
            rt.sessions_dirty = true;
        }
        BusId::Stream => rt.preset.stream_master_fader = clamped,
    }
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetMasterFader {
        bus,
        fader: clamped,
    });
}

#[tauri::command]
fn set_master_mute(state: State<'_, AppState>, bus: BusId, muted: bool) {
    let mut rt = state.runtime.lock().unwrap();
    match bus {
        BusId::Personal => {
            rt.preset.personal_master_mute = muted;
            rt.sessions_dirty = true;
        }
        BusId::Stream => rt.preset.stream_master_mute = muted,
    }
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetMasterMute { bus, muted });
}

#[tauri::command]
fn set_chatmix(state: State<'_, AppState>, value: f32) {
    let mut rt = state.runtime.lock().unwrap();
    let clamped = value.clamp(-1.0, 1.0);
    rt.preset.chatmix = clamped;
    rt.sessions_dirty = true;
    rt.mark_preset_dirty();
    rt.handle.send(EngineCommand::SetChatMix { value: clamped });
}

#[tauri::command]
fn set_streamer_mode(state: State<'_, AppState>, enabled: bool) {
    {
        let mut rt = state.runtime.lock().unwrap();
        rt.preset.streamer_mode = enabled;
        rt.handle.send(EngineCommand::SetStreamerMode { enabled });
        save_last_session(&rt.preset);
    }
    state.rebuild_audio();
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
    Ok(list_audio_devices(state))
}

#[tauri::command]
fn set_channel_output_device(
    state: State<'_, AppState>,
    channel: ChannelId,
    device: Option<String>,
) -> Result<MixerPreset, String> {
    if channel == ChannelId::Mic {
        return Err("Mic uses an input device rather than a playback output device.".to_string());
    }
    let (updated, is_linked, routes, targets, ch_outputs) = {
        let mut rt = state.runtime.lock().unwrap();
        for ch in &rt.preset.channels {
            if would_create_feedback_loop(ch.input_device.as_deref(), &[device.as_deref()]) {
                return Err(format!(
                    "Blocked routing: output device would create an audio feedback loop with {} channel input.",
                    ch.id.label()
                ));
            }
        }
        let linked = rt.preset.link_output_devices;
        if linked {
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
            linked,
            rt.routes.clone(),
            rt.compute_session_targets(),
            rt.channel_effective_outputs(),
        )
    };

    // 1. When linked, switch Windows' actual system default playback endpoint so all apps switch immediately!
    if is_linked {
        if let Some(dev_name) = device.as_deref() {
            set_system_default_render_device(dev_name)?;
        }
    }

    // 2. Also update Windows per-app playback endpoints for all apps routed to the affected channel(s)
    let sessions = enumerate_and_sync(&routes, Some(&targets));
    {
        let mut rt = state.runtime.lock().unwrap();
        sync_windows_app_endpoints(&sessions, &ch_outputs, &mut rt.applied_pid_devices, true);
    }

    state.rebuild_audio();
    Ok(updated)
}

#[tauri::command]
fn set_link_output_devices(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<MixerPreset, String> {
    let (updated, needs_rebuild, unified_dev, routes, targets, ch_outputs) = {
        let mut rt = state.runtime.lock().unwrap();
        rt.preset.link_output_devices = enabled;
        let mut rebuild = false;
        let mut unified = None;
        if enabled {
            unified = rt.preset.channels[ChannelId::Game.index()]
                .output_device
                .clone()
                .or_else(|| rt.preset.personal_output_device.clone());
            rt.preset.personal_output_device = unified.clone();
            for ch_id in [ChannelId::Game, ChannelId::Chat, ChannelId::Media, ChannelId::Aux] {
                if rt.preset.channels[ch_id.index()].output_device != unified {
                    rt.preset.channels[ch_id.index()].output_device = unified.clone();
                    rebuild = true;
                }
            }
        }
        save_last_session(&rt.preset);
        (
            rt.preset.clone(),
            rebuild,
            unified,
            rt.routes.clone(),
            rt.compute_session_targets(),
            rt.channel_effective_outputs(),
        )
    };

    if enabled {
        if let Some(dev_name) = unified_dev.as_deref() {
            set_system_default_render_device(dev_name)?;
        }
        let sessions = enumerate_and_sync(&routes, Some(&targets));
        let mut rt = state.runtime.lock().unwrap();
        sync_windows_app_endpoints(&sessions, &ch_outputs, &mut rt.applied_pid_devices, true);
    }

    if needs_rebuild {
        state.rebuild_audio();
    }
    Ok(updated)
}

#[tauri::command]
fn set_output_device(
    state: State<'_, AppState>,
    bus: BusId,
    device: Option<String>,
) -> Result<AudioDeviceList, String> {
    let (apply_sys_default, routes, targets, ch_outputs) = {
        let mut rt = state.runtime.lock().unwrap();
        for ch in &rt.preset.channels {
            if would_create_feedback_loop(ch.input_device.as_deref(), &[device.as_deref()]) {
                return Err(format!(
                    "Blocked routing: output device would create an audio feedback loop with {} channel input.",
                    ch.id.label()
                ));
            }
        }
        let mut sys_def = false;
        match bus {
            BusId::Personal => {
                rt.preset.personal_output_device = device.clone();
                if rt.preset.link_output_devices {
                    sys_def = true;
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
            sys_def,
            rt.routes.clone(),
            rt.compute_session_targets(),
            rt.channel_effective_outputs(),
        )
    };

    if apply_sys_default {
        if let Some(dev_name) = device.as_deref() {
            set_system_default_render_device(dev_name)?;
        }
        let sessions = enumerate_and_sync(&routes, Some(&targets));
        let mut rt = state.runtime.lock().unwrap();
        sync_windows_app_endpoints(&sessions, &ch_outputs, &mut rt.applied_pid_devices, true);
    }

    state.rebuild_audio();
    Ok(list_audio_devices(state))
}

#[tauri::command]
fn list_presets() -> Vec<PresetSummary> {
    list_all_presets()
}

#[tauri::command]
fn apply_preset(state: State<'_, AppState>, name: String) -> Result<MixerPreset, String> {
    let loaded = load_preset_by_name(&name)?;
    let (preset_copy, needs_audio_rebuild) = {
        let mut rt = state.runtime.lock().unwrap();
        // Preserve active device bindings AND custom app routes while applying DSP/fader preset
        let prev_mic_capture =
            !rt.preset.channels[ChannelId::Mic.index()].personal_mute || rt.preset.streamer_mode;
        let link_outs = rt.preset.link_output_devices;
        let personal_dev = rt.preset.personal_output_device.clone();
        let stream_dev = rt.preset.stream_output_device.clone();
        let existing_routes = rt.preset.app_routes.clone();
        let in_devs: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].input_device.clone());
        let out_devs: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].output_device.clone());

        rt.preset = loaded;
        rt.preset.link_output_devices = link_outs;
        rt.preset.personal_output_device = personal_dev;
        rt.preset.stream_output_device = stream_dev;
        rt.preset.app_routes = existing_routes;
        for (i, d) in in_devs.into_iter().enumerate() {
            rt.preset.channels[i].input_device = d;
        }
        for (i, d) in out_devs.into_iter().enumerate() {
            rt.preset.channels[i].output_device = d;
        }
        rt.rebuild_routes_map();
        rt.mic_vol_dirty = true;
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
fn save_preset(state: State<'_, AppState>, name: String) -> Result<PresetSummary, String> {
    let mut rt = state.runtime.lock().unwrap();
    rt.preset.name = name;
    save_last_session(&rt.preset);
    save_user_preset(rt.preset.clone())
}

#[tauri::command]
fn delete_preset(name: String) -> Result<(), String> {
    delete_user_preset(&name)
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
        let in_devs: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].input_device.clone());
        let out_devs: [Option<String>; NUM_CHANNELS] =
            core::array::from_fn(|i| rt.preset.channels[i].output_device.clone());

        rt.preset = parsed;
        rt.preset.link_output_devices = link_outs;
        rt.preset.personal_output_device = personal_dev;
        rt.preset.stream_output_device = stream_dev;
        if rt.preset.app_routes.is_empty() {
            rt.preset.app_routes = existing_routes;
        }
        for (i, d) in in_devs.into_iter().enumerate() {
            rt.preset.channels[i].input_device = d;
        }
        for (i, d) in out_devs.into_iter().enumerate() {
            rt.preset.channels[i].output_device = d;
        }
        rt.rebuild_routes_map();
        rt.mic_vol_dirty = true;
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
fn get_autostart_enabled() -> bool {
    is_autostart_enabled()
}

#[tauri::command]
fn set_autostart(enabled: bool) -> Result<bool, String> {
    set_autostart_enabled(enabled)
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

fn spawn_telemetry_and_session_worker(app: AppHandle) {
    let latest_win_peaks = Arc::new(Mutex::new(WindowsPeakSnapshot::default()));

    // Dedicated 30 Hz non-real-time Windows WASAPI meter sampler thread (feeds live VU meters
    // for routed Windows playback apps, default Mic capture, and Master Bus without touching RT audio).
    {
        let app_meter = app.clone();
        let peaks_out = Arc::clone(&latest_win_peaks);
        std::thread::spawn(move || {
            let mut sampler = WindowsMeterSampler::new();
            loop {
                std::thread::sleep(Duration::from_millis(33)); // ~30 Hz
                let routes = {
                    let Some(state) = app_meter.try_state::<AppState>() else {
                        continue;
                    };
                    let cloned = state.runtime.lock().unwrap().routes.clone();
                    cloned
                };
                let snap = sampler.sample(&routes);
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
        let mut last_mic_muted: Option<bool> = None;
        let mut last_dsp_frame = MeterFrame::default();
        let mut last_render_sig: Option<(Vec<String>, Option<String>)> = None;

        loop {
            std::thread::sleep(Duration::from_millis(16)); // ~60 Hz UI meter cadence

            let Some(state) = app.try_state::<AppState>() else {
                continue;
            };

            // 1. Drain latest DSP meter frame and merge with live Windows WASAPI stereo peak meters
            {
                let mut rx = state.meter_rx.lock().unwrap();
                while let Some(frame) = rx.try_pop() {
                    last_dsp_frame = frame;
                }
            }
            let win_peaks = latest_win_peaks
                .lock()
                .map(|g| *g)
                .unwrap_or_default();
            let mic_dsp_active = {
                let rt = state.runtime.lock().unwrap();
                let mic = &rt.preset.channels[ChannelId::Mic.index()];
                mic.test_signal != TestSignalType::Off
                    || (mic.input_device.is_some()
                        && (!mic.personal_mute || rt.preset.streamer_mode))
            };
            let mut merged = last_dsp_frame;
            for idx in 0..NUM_CHANNELS {
                // When Mic DSP is actively running (MON on, Streamer Mode on, or Test Gen active),
                // keep the true post-RNNoise/post-Gate meter instead of mixing in the raw pre-DSP Windows mic peak.
                if idx == ChannelId::Mic.index() && mic_dsp_active {
                    continue;
                }
                merge_channel_peak(
                    &mut merged.channels[idx],
                    win_peaks.channels_l[idx],
                    win_peaks.channels_r[idx],
                );
            }
            merge_channel_peak(
                &mut merged.personal_master,
                win_peaks.master_l,
                win_peaks.master_r,
            );
            let _ = app.emit("mixer://meters", merged);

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

            // 1b. Poll Windows hardware microphone mute state every 250 ms so physical mic button taps stay synced
            if last_mic_poll.elapsed() >= Duration::from_millis(250) {
                last_mic_poll = Instant::now();
                let mic_dev = {
                    let rt = state.runtime.lock().unwrap();
                    rt.preset.channels[ChannelId::Mic.index()]
                        .input_device
                        .clone()
                };
                let status = get_hardware_mic_status(mic_dev.as_deref());
                if last_mic_muted != Some(status.muted) {
                    last_mic_muted = Some(status.muted);
                    let _ = app.emit("mixer://mic-hw-status", status);
                }
            }

            // 2. Sync Windows per-app audio sessions when dirty or periodically, and push live list to UI
            let sync_payload = {
                let mut rt = state.runtime.lock().unwrap();
                let due = rt.sessions_dirty
                    || last_session_sync.elapsed() >= Duration::from_millis(1200);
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
                let sessions = enumerate_and_sync(&routes, Some(&targets));
                {
                    let mut rt = state.runtime.lock().unwrap();
                    sync_windows_app_endpoints(
                        &sessions,
                        &ch_outputs,
                        &mut rt.applied_pid_devices,
                        false,
                    );
                }
                let _ = app.emit("mixer://sessions", sessions);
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
            if last_hotplug_check.elapsed() >= Duration::from_secs(2) {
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

                if let Some(prev_sig) = &last_render_sig {
                    if prev_sig != &cur_sig {
                        devices_changed = true;
                        let default_changed_externally = prev_sig.1 != cur_sig.1;
                        if default_changed_externally {
                            if let Some(new_def) = cur_default {
                                let mut rt = state.runtime.lock().unwrap();
                                if rt.preset.link_output_devices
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

                if needs_rebuild {
                    state.rebuild_audio();
                }
                if devices_changed {
                    let _ = app.emit("mixer://devices-changed", ());
                }
            }
        }
    });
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
    let Some(_instance_guard) = SingleInstanceGuard::acquire() else {
        // Another instance of AudioMix is already running in the background
        return;
    };

    let start_minimized = std::env::args().any(|a| a == "--minimized" || a == "--background");

    let initial_preset = load_last_session();
    let (supervisor, stream_meta, handle, meter_rx) = AudioSupervisor::spawn(&initial_preset);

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
        sessions_dirty: true,
        mic_vol_dirty: false,
        preset_dirty: false,
        last_preset_change: Instant::now(),
    }));
    let meter_rx = Arc::new(Mutex::new(meter_rx));

    tauri::Builder::default()
        .manage(AppState { runtime, meter_rx })
        .setup(move |app| {
            // Hide main window immediately when launched at Windows boot with `--minimized`
            if start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            // Build Windows System Tray icon & context menu
            let open_item = MenuItem::with_id(app, "tray_open", "Open AudioMix", true, None::<&str>)?;
            let mic_item = MenuItem::with_id(
                app,
                "tray_mic_mute",
                "Toggle Microphone Mute",
                true,
                None::<&str>,
            )?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "tray_quit", "Quit AudioMix", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &mic_item, &sep, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::with_id("audiomix-tray")
                .menu(&menu)
                .tooltip("AudioMix — Running in background")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "tray_open" => show_main_window(app),
                    "tray_mic_mute" => {
                        if let Some(state) = app.try_state::<AppState>() {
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
                                let _ = app.emit("mixer://mic-hw-status", updated);
                            }
                        }
                    }
                    "tray_quit" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            let p = state.runtime.lock().unwrap().preset.clone();
                            save_last_session(&p);
                        }
                        app.exit(0);
                    }
                    _ => {}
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
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            spawn_telemetry_and_session_worker(app.handle().clone());
            let focus_handle = app.handle().clone();
            spawn_focus_listener(move || {
                show_main_window(&focus_handle);
            });
            // Align physical SteelSeries Alias red-"X" LED with Windows mic mute state once on launch
            if let Some(state) = app.try_state::<AppState>() {
                let mic_dev = state.runtime.lock().unwrap().preset.channels[ChannelId::Mic.index()]
                    .input_device
                    .clone();
                let init_status = get_hardware_mic_status(mic_dev.as_deref());
                if init_status.available
                    && init_status.device_name.to_ascii_lowercase().contains("alias")
                {
                    let _ = set_alias_hardware_mute(init_status.muted);
                }
            }
            let alias_handle = app.handle().clone();
            spawn_alias_mute_listener(move |muted| {
                let Some(state) = alias_handle.try_state::<AppState>() else {
                    return;
                };
                let mic_dev = {
                    let mut rt = state.runtime.lock().unwrap();
                    rt.preset.channels[ChannelId::Mic.index()].stream_mute = muted;
                    rt.handle.send(EngineCommand::SetBusMute {
                        ch: ChannelId::Mic,
                        bus: BusId::Stream,
                        muted,
                    });
                    rt.preset.channels[ChannelId::Mic.index()]
                        .input_device
                        .clone()
                };
                if let Ok(updated) = set_windows_mic_mute_only(mic_dev.as_deref(), muted) {
                    let _ = alias_handle.emit("mixer://mic-hw-status", updated);
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            // Clicking window Close (X) minimizes AudioMix to the system tray instead of quitting
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_mixer_state,
            list_audio_devices,
            list_app_sessions,
            set_app_route,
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
            set_gate,
            set_compressor,
            set_limiter,
            set_denoise,
            set_test_signal,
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
            get_autostart_enabled,
            set_autostart,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AudioMix");
}
