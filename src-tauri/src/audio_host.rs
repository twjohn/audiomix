use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use audio_engine::create_mixer_engine_with_tap;
use audio_engine::dsp::smoother::enable_ftz_daz;
use audio_engine::graph::AudioBuffer;
use audio_engine::policy_config::{
    is_virtual_audio_device_name, list_active_render_endpoints, VirtualCablePair,
};
use audio_engine::protocol::{MeterFrame, MixerPreset, NUM_CHANNELS};
use audio_engine::resample::{AdaptiveInputConsumer, AdaptiveInputProducer};
use audio_engine::rt_priority::MmcssAudioGuard;
use audio_engine::usbip_audio::{NativeVirtualAudioHost, NativeVirtualStatus};
use audio_engine::EngineHandle;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, Device, SampleFormat, Stream, StreamConfig};
use ringbuf::HeapCons;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub is_virtual: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceList {
    pub inputs: Vec<AudioDeviceInfo>,
    pub outputs: Vec<AudioDeviceInfo>,
    pub virtual_cables: Vec<VirtualCablePair>,
    pub native_virtual: NativeVirtualStatus,
    pub engine_sample_rate: u32,
    pub active_personal_output: Option<String>,
    pub active_stream_output: Option<String>,
    pub stream_healthy: bool,
}

#[derive(Debug, Clone)]
pub struct StreamMeta {
    pub sample_rate: u32,
    pub active_personal_output: Option<String>,
    pub active_stream_output: Option<String>,
    pub mic_capture_active: bool,
    pub device_error: Arc<AtomicBool>,
}

fn is_virtual_name(name: &str) -> bool {
    is_virtual_audio_device_name(name)
}

pub fn enumerate_devices() -> (Vec<AudioDeviceInfo>, Vec<AudioDeviceInfo>) {
    let host = cpal::default_host();
    let default_in = host
        .default_input_device()
        .and_then(|d| d.name().ok())
        .unwrap_or_default();
    let default_out = host
        .default_output_device()
        .and_then(|d| d.name().ok())
        .unwrap_or_default();

    let mut inputs = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for dev in devs {
            if let Ok(name) = dev.name() {
                let (sr, ch) = dev
                    .default_input_config()
                    .map(|c| (c.sample_rate().0, c.channels()))
                    .unwrap_or((48_000, 2));
                inputs.push(AudioDeviceInfo {
                    is_default: name == default_in,
                    is_virtual: is_virtual_name(&name),
                    name,
                    sample_rate: sr,
                    channels: ch,
                });
            }
        }
    }

    let mut outputs = Vec::new();
    let render_eps = list_active_render_endpoints();
    if !render_eps.is_empty() {
        // Use authoritative Windows MMDevice list with "#1"/"#2" disambiguation for identical monitors
        let cpal_rates: Vec<(String, u32, u16)> = host
            .output_devices()
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|dev| {
                let name = dev.name().ok()?;
                let (sr, ch) = dev
                    .default_output_config()
                    .map(|c| (c.sample_rate().0, c.channels()))
                    .unwrap_or((48_000, 2));
                Some((name, sr, ch))
            })
            .collect();

        for ep in render_eps {
            let (sr, ch) = cpal_rates
                .iter()
                .find(|(n, _, _)| n.eq_ignore_ascii_case(&ep.name))
                .map(|(_, sr, ch)| (*sr, *ch))
                .unwrap_or((48_000, 2));
            outputs.push(AudioDeviceInfo {
                is_default: ep.is_default,
                is_virtual: is_virtual_name(&ep.display_name),
                name: ep.display_name,
                sample_rate: sr,
                channels: ch,
            });
        }
    } else if let Ok(devs) = host.output_devices() {
        for dev in devs {
            if let Ok(name) = dev.name() {
                let (sr, ch) = dev
                    .default_output_config()
                    .map(|c| (c.sample_rate().0, c.channels()))
                    .unwrap_or((48_000, 2));
                outputs.push(AudioDeviceInfo {
                    is_default: name == default_out,
                    is_virtual: is_virtual_name(&name),
                    name,
                    sample_rate: sr,
                    channels: ch,
                });
            }
        }
    }

    (inputs, outputs)
}

fn split_disambiguation_suffix(name: &str) -> (&str, Option<usize>) {
    if let Some((base, suffix)) = name.rsplit_once(" #") {
        if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(idx) = suffix.parse::<usize>() {
                if idx >= 1 {
                    return (base, Some(idx));
                }
            }
        }
    }
    (name, None)
}

fn find_output_device(preferred: Option<&str>) -> Option<Device> {
    let host = cpal::default_host();
    if let Some(target) = preferred {
        let (base_target, ordinal) = split_disambiguation_suffix(target);
        if let Ok(devs) = host.output_devices() {
            let mut matching: Vec<Device> = devs
                .filter(|d| {
                    d.name()
                        .ok()
                        .map(|n| n == target || n.eq_ignore_ascii_case(base_target))
                        .unwrap_or(false)
                })
                .collect();
            if let Some(n) = ordinal {
                if n <= matching.len() {
                    return Some(matching.swap_remove(n - 1));
                }
            }
            if !matching.is_empty() {
                return Some(matching.swap_remove(0));
            }
        }
    }
    host.default_output_device()
}

fn find_input_device(preferred: Option<&str>) -> Option<Device> {
    let host = cpal::default_host();
    if let Some(target) = preferred {
        if let Ok(mut devs) = host.input_devices() {
            if let Some(found) = devs.find(|d| d.name().ok().as_deref() == Some(target)) {
                return Some(found);
            }
        }
    }
    None
}

/// Find the microphone capture device, falling back to Windows' Default Microphone
/// (skipping virtual cables when possible) when `preferred` is `None` or unplugged.
fn find_mic_input_device(preferred: Option<&str>) -> Option<Device> {
    if let Some(dev) = find_input_device(preferred) {
        return Some(dev);
    }
    let host = cpal::default_host();
    if let Some(def) = host.default_input_device() {
        let name = def.name().unwrap_or_default();
        if !is_virtual_audio_device_name(&name) {
            return Some(def);
        }
    }
    if let Ok(devs) = host.input_devices() {
        for dev in devs {
            let name = dev.name().unwrap_or_default();
            if !name.is_empty() && !is_virtual_audio_device_name(&name) {
                return Some(dev);
            }
        }
    }
    host.default_input_device()
}

fn strip_disambiguation_suffix(name: &str) -> (&str, Option<usize>) {
    if let Some((prefix, suffix)) = name.rsplit_once(" #") {
        if let Ok(n) = suffix.parse::<usize>() {
            if n >= 1 {
                return (prefix.trim(), Some(n));
            }
        }
    }
    (name.trim(), None)
}

fn is_same_output_device(
    candidate: &str,
    primary_pref: Option<&str>,
    active_primary_raw: Option<&str>,
) -> bool {
    if let Some(pref) = primary_pref {
        if candidate.eq_ignore_ascii_case(pref) {
            return true;
        }
        // If both carry explicit `#N` monitor ordinals, different ordinals are distinct endpoints
        let (c_base, c_ord) = strip_disambiguation_suffix(candidate);
        let (p_base, p_ord) = strip_disambiguation_suffix(pref);
        if c_base.eq_ignore_ascii_case(p_base) {
            if let (Some(co), Some(po)) = (c_ord, p_ord) {
                return co == po;
            }
        }
    }
    if let Some(raw) = active_primary_raw {
        if candidate.eq_ignore_ascii_case(raw) {
            return true;
        }
        let (c_base, c_ord) = strip_disambiguation_suffix(candidate);
        if c_base.eq_ignore_ascii_case(raw.trim()) && (c_ord.is_none() || c_ord == Some(1)) {
            return true;
        }
    }
    false
}

/// `!Send` stream bundle owned exclusively by the dedicated `AudioSupervisor` thread.
struct ActiveStreams {
    _personal_out: Option<Stream>,
    _aux_outs: Vec<Stream>,
    _stream_out: Option<Stream>,
    _inputs: Vec<Stream>,
    fallback_stop: Option<Arc<AtomicBool>>,
}

impl Drop for ActiveStreams {
    fn drop(&mut self) {
        if let Some(flag) = &self.fallback_stop {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

type EngineTuple = (
    StreamMeta,
    EngineHandle,
    HeapCons<MeterFrame>,
    HeapCons<[f32; 5]>,
);

enum SupervisorMsg {
    Rebuild {
        preset: Box<MixerPreset>,
        reply: Sender<EngineTuple>,
    },
}

/// `Send + Sync` handle to the dedicated OS audio stream owner thread.
/// Keeps Windows WASAPI `cpal::Stream` COM objects strictly pinned to one thread.
#[derive(Clone)]
pub struct AudioSupervisor {
    tx: Sender<SupervisorMsg>,
}

impl AudioSupervisor {
    pub fn spawn(
        initial_preset: &MixerPreset,
        native_host: Arc<NativeVirtualAudioHost>,
    ) -> (
        Self,
        StreamMeta,
        EngineHandle,
        HeapCons<MeterFrame>,
        HeapCons<[f32; 5]>,
    ) {
        let (tx, rx) = mpsc::channel::<SupervisorMsg>();
        let (init_tx, init_rx) = mpsc::channel();
        let initial_clone = initial_preset.clone();

        std::thread::Builder::new()
            .name("audiomix-wasapi-supervisor".to_string())
            .spawn(move || {
                let (mut active, meta, handle, meter_rx, tap_rx) =
                    build_streams(&initial_clone, &native_host);
                let _ = init_tx.send((meta, handle, meter_rx, tap_rx));

                while let Ok(msg) = rx.recv() {
                    match msg {
                        SupervisorMsg::Rebuild { preset, reply } => {
                            // Drop old WASAPI streams cleanly on this thread before opening new ones
                            drop(active);
                            let (new_active, new_meta, new_handle, new_meter_rx, new_tap_rx) =
                                build_streams(&preset, &native_host);
                            active = new_active;
                            let _ = reply.send((new_meta, new_handle, new_meter_rx, new_tap_rx));
                        }
                    }
                }
                drop(active);
            })
            .expect("failed to spawn audio supervisor thread");

        let (meta, handle, meter_rx, tap_rx) = init_rx
            .recv()
            .expect("audio supervisor failed to initialize");

        (Self { tx }, meta, handle, meter_rx, tap_rx)
    }

    pub fn rebuild(&self, preset: &MixerPreset) -> Result<EngineTuple, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(SupervisorMsg::Rebuild {
                preset: Box::new(preset.clone()),
                reply: reply_tx,
            })
            .map_err(|_| "Audio supervisor thread unavailable".to_string())?;
        reply_rx
            .recv()
            .map_err(|_| "Audio supervisor rebuild canceled".to_string())
    }
}

fn build_streams(
    preset: &MixerPreset,
    native_host: &NativeVirtualAudioHost,
) -> (
    ActiveStreams,
    StreamMeta,
    EngineHandle,
    HeapCons<MeterFrame>,
    HeapCons<[f32; 5]>,
) {
    let device_error = Arc::new(AtomicBool::new(false));
    // Determine primary Personal Output device (channel 0 / Game or Personal Master fallback)
    let primary_pref = if preset.link_output_devices {
        preset
            .personal_output_device
            .as_deref()
            .or(preset.channels[0].output_device.as_deref())
    } else {
        preset.channels[0]
            .output_device
            .as_deref()
            .or(preset.personal_output_device.as_deref())
    };
    let personal_dev = find_output_device(primary_pref);

    let (sample_rate, out_channels, out_config, active_personal_name) =
        if let Some(dev) = &personal_dev {
            let name = dev.name().ok();
            let def_cfg = dev.default_output_config().ok();
            let sr = def_cfg.as_ref().map(|c| c.sample_rate().0).unwrap_or(48_000);
            let ch = def_cfg.as_ref().map(|c| c.channels()).unwrap_or(2);
            let cfg = StreamConfig {
                channels: ch,
                sample_rate: cpal::SampleRate(sr),
                buffer_size: BufferSize::Default,
            };
            (sr, ch as usize, Some(cfg), name)
        } else {
            (48_000, 2, None, None)
        };

    // Optional separate Stream Mix output device bridged via lock-free ASRC stereo ring buffer
    let mut stream_out_stream: Option<Stream> = None;
    let mut active_stream_name: Option<String> = None;
    let mut stream_bus_tx: Option<AdaptiveInputProducer> = None;

    if let Some(stream_dev_name) = preset.stream_output_device.as_deref() {
        if !is_same_output_device(stream_dev_name, primary_pref, active_personal_name.as_deref()) {
            if let Some(s_dev) = find_output_device(Some(stream_dev_name)) {
                if let Ok(s_def) = s_dev.default_output_config() {
                    let s_sr = s_def.sample_rate().0;
                    let s_ch = s_def.channels() as usize;
                    let s_cfg = StreamConfig {
                        channels: s_def.channels(),
                        sample_rate: cpal::SampleRate(s_sr),
                        buffer_size: BufferSize::Default,
                    };
                    let (prod, mut cons) = AdaptiveInputConsumer::pair(sample_rate, s_sr, 8192);
                    let mut pull_l = vec![0.0_f32; 4096];
                    let mut pull_r = vec![0.0_f32; 4096];
                    let err_flag = Arc::clone(&device_error);
                    let built = s_dev.build_output_stream(
                        &s_cfg,
                        move |data: &mut [f32], _| {
                            enable_ftz_daz();
                            let ch = s_ch.max(1);
                            let total = data.len() / ch;
                            let mut off = 0;
                            while off < total {
                                let n = (total - off).min(pull_l.len());
                                cons.pull_stereo(&mut pull_l[..n], &mut pull_r[..n]);
                                for i in 0..n {
                                    let base = (off + i) * ch;
                                    let l = pull_l[i];
                                    let r = pull_r[i];
                                    if ch == 1 {
                                        data[base] = 0.5 * (l + r);
                                    } else {
                                        data[base] = l;
                                        data[base + 1] = r;
                                        for extra in 2..ch {
                                            data[base + extra] = 0.0;
                                        }
                                    }
                                }
                                off += n;
                            }
                        },
                        move |_| {
                            err_flag.store(true, Ordering::Relaxed);
                        },
                        None,
                    );
                    if let Ok(st) = built {
                        if st.play().is_ok() {
                            stream_out_stream = Some(st);
                            active_stream_name = s_dev.name().ok();
                            stream_bus_tx = Some(prod);
                        }
                    }
                }
            }
        }
    }

    // Per-channel input streams (Native USB/IP Speakers, Mic, or external Virtual Cables) with adaptive ASRC
    native_host.clear_all_producers();
    let mut input_streams: Vec<Stream> = Vec::new();
    let mut input_consumers: [Option<AdaptiveInputConsumer>; NUM_CHANNELS] =
        core::array::from_fn(|_| None);

    for (ch_idx, ch_state) in preset.channels.iter().enumerate() {
        // Native AudioMix Virtual Speakers (0..4): bind lock-free SPSC producer directly to our
        // embedded USB/IP UAC1 server (48 kHz stereo PCM -> AdaptiveInputConsumer -> RT MixerGraph).
        if ch_idx < 4 && preset.native_virtual_speakers {
            let (prod, cons) = AdaptiveInputConsumer::pair(48_000, sample_rate, 8192);
            native_host.bind_channel_producer(ch_idx, Some(prod));
            input_consumers[ch_idx] = Some(cons);
            continue;
        }
        // Always keep a WASAPI Shared Mode capture stream open on the Mic channel so live
        // Mic VU, LUFS, RTA, Noise Gate, Compressor GR, 5s Mic Check, 5s Loopback Test, and
        // Voice Auto-Ducking work continuously even when MON (sidetone) & Streamer Mode are off.
        // Shared Mode allows Discord/OBS/games to capture the same microphone with zero conflict,
        // while `personal_mute` keeps headphone sidetone completely silent when MON is off.
        let is_mic = ch_idx == audio_engine::protocol::ChannelId::Mic.index();
        let in_dev = if is_mic {
            find_mic_input_device(ch_state.input_device.as_deref())
        } else {
            let Some(dev_name) = ch_state.input_device.as_deref() else {
                continue;
            };
            find_input_device(Some(dev_name))
        };
        let Some(in_dev) = in_dev else {
            continue;
        };
        let Ok(in_def) = in_dev.default_input_config() else {
            continue;
        };
        let in_sr = in_def.sample_rate().0;
        let in_ch = in_def.channels() as usize;
        let in_cfg = StreamConfig {
            channels: in_def.channels(),
            sample_rate: cpal::SampleRate(in_sr),
            buffer_size: BufferSize::Default,
        };

        let (mut prod, cons) = AdaptiveInputConsumer::pair(in_sr, sample_rate, 4096);
        let err_flag = Arc::clone(&device_error);

        let stream_res = match in_def.sample_format() {
            SampleFormat::F32 => in_dev.build_input_stream(
                &in_cfg,
                move |data: &[f32], _| {
                    prod.push_interleaved(data, in_ch);
                },
                move |_| {
                    err_flag.store(true, Ordering::Relaxed);
                },
                None,
            ),
            SampleFormat::I16 => {
                // Pre-allocated scratch conversion buffer owned by callback closure (zero RT alloc)
                let mut conv = vec![0.0_f32; 4096];
                in_dev.build_input_stream(
                    &in_cfg,
                    move |data: &[i16], _| {
                        let n = data.len().min(conv.len());
                        for i in 0..n {
                            conv[i] = (data[i] as f32) / 32768.0;
                        }
                        prod.push_interleaved(&conv[..n], in_ch);
                    },
                    move |_| {
                        err_flag.store(true, Ordering::Relaxed);
                    },
                    None,
                )
            }
            _ => continue,
        };

        if let Ok(st) = stream_res {
            if st.play().is_ok() {
                input_streams.push(st);
                input_consumers[ch_idx] = Some(cons);
            }
        }
    }

    // Build optional independent secondary output streams for playback channels routed to
    // a different WASAPI output device than the primary Personal Output (bridged with ASRC).
    let mut aux_out_streams: Vec<Stream> = Vec::new();
    let mut aux_out_txs: Vec<AdaptiveInputProducer> = Vec::new();
    let mut aux_dev_names: Vec<String> = Vec::new();
    let mut channel_output_bus: [u8; NUM_CHANNELS] = [0; NUM_CHANNELS];

    if !preset.link_output_devices {
        for ch_idx in 0..4 {
            let Some(dev_name) = preset.channels[ch_idx].output_device.as_deref() else {
                continue;
            };
            if is_same_output_device(dev_name, primary_pref, active_personal_name.as_deref()) {
                continue;
            }
            if let Some(existing) = aux_dev_names.iter().position(|n| n == dev_name) {
                channel_output_bus[ch_idx] = (existing + 1) as u8;
                continue;
            }
            let Some(aux_dev) = find_output_device(Some(dev_name)) else {
                continue;
            };
            let Ok(aux_def) = aux_dev.default_output_config() else {
                continue;
            };
            let aux_sr = aux_def.sample_rate().0;
            let aux_ch = aux_def.channels() as usize;
            let aux_cfg = StreamConfig {
                channels: aux_def.channels(),
                sample_rate: cpal::SampleRate(aux_sr),
                buffer_size: BufferSize::Default,
            };
            let (prod, mut cons) = AdaptiveInputConsumer::pair(sample_rate, aux_sr, 8192);
            let mut pull_l = vec![0.0_f32; 4096];
            let mut pull_r = vec![0.0_f32; 4096];
            let err_flag = Arc::clone(&device_error);
            let built = aux_dev.build_output_stream(
                &aux_cfg,
                move |data: &mut [f32], _| {
                    enable_ftz_daz();
                    let ch = aux_ch.max(1);
                    let total = data.len() / ch;
                    let mut off = 0;
                    while off < total {
                        let n = (total - off).min(pull_l.len());
                        cons.pull_stereo(&mut pull_l[..n], &mut pull_r[..n]);
                        for i in 0..n {
                            let base = (off + i) * ch;
                            let l = pull_l[i];
                            let r = pull_r[i];
                            if ch == 1 {
                                data[base] = 0.5 * (l + r);
                            } else {
                                data[base] = l;
                                data[base + 1] = r;
                                for extra in 2..ch {
                                    data[base + extra] = 0.0;
                                }
                            }
                        }
                        off += n;
                    }
                },
                move |_| {
                    err_flag.store(true, Ordering::Relaxed);
                },
                None,
            );
            if let Ok(st) = built {
                if st.play().is_ok() {
                    aux_out_streams.push(st);
                    aux_out_txs.push(prod);
                    aux_dev_names.push(dev_name.to_string());
                    channel_output_bus[ch_idx] = aux_dev_names.len() as u8;
                }
            }
        }
    }

    // Attempt to open live WASAPI Personal Output stream
    const MAX_FRAMES: usize = 8192;
    if let (Some(dev), Some(cfg)) = (personal_dev, out_config) {
        let (mut graph, handle, meter_rx, tap_rx) =
            create_mixer_engine_with_tap(sample_rate, preset);
        let mut ch_bufs: [AudioBuffer; NUM_CHANNELS] =
            core::array::from_fn(|_| AudioBuffer::new(MAX_FRAMES));
        let mut personal_buf = AudioBuffer::new(MAX_FRAMES);
        let mut stream_buf = AudioBuffer::new(MAX_FRAMES);
        let mut aux_bufs: Vec<AudioBuffer> = (0..aux_out_txs.len())
            .map(|_| AudioBuffer::new(MAX_FRAMES))
            .collect();

        let mic_capture_active =
            input_consumers[audio_engine::protocol::ChannelId::Mic.index()].is_some();
        let err_flag = Arc::clone(&device_error);
        let mut rt_initialized = false;
        let mut _mmcss_guard: Option<MmcssAudioGuard> = None;
        let built = dev.build_output_stream(
            &cfg,
            move |data: &mut [f32], _| {
                if !rt_initialized {
                    enable_ftz_daz();
                    _mmcss_guard = Some(MmcssAudioGuard::register_pro_audio());
                    rt_initialized = true;
                }
                let t0 = Instant::now();
                let ch_count = out_channels.max(1);
                let total_frames = data.len() / ch_count;
                let mut offset = 0;

                while offset < total_frames {
                    let chunk = (total_frames - offset).min(MAX_FRAMES);

                    for idx in 0..NUM_CHANNELS {
                        if let Some(cons) = &mut input_consumers[idx] {
                            cons.pull_stereo(
                                &mut ch_bufs[idx].left[..chunk],
                                &mut ch_bufs[idx].right[..chunk],
                            );
                        } else {
                            ch_bufs[idx].clear(chunk);
                        }
                    }

                    let inputs: [(&[f32], &[f32]); NUM_CHANNELS] = [
                        (&ch_bufs[0].left[..chunk], &ch_bufs[0].right[..chunk]),
                        (&ch_bufs[1].left[..chunk], &ch_bufs[1].right[..chunk]),
                        (&ch_bufs[2].left[..chunk], &ch_bufs[2].right[..chunk]),
                        (&ch_bufs[3].left[..chunk], &ch_bufs[3].right[..chunk]),
                        (&ch_bufs[4].left[..chunk], &ch_bufs[4].right[..chunk]),
                    ];

                    graph.process_block_routed(
                        &inputs,
                        &channel_output_bus,
                        &mut personal_buf.left[..chunk],
                        &mut personal_buf.right[..chunk],
                        &mut aux_bufs,
                        &mut stream_buf.left[..chunk],
                        &mut stream_buf.right[..chunk],
                    );

                    for i in 0..chunk {
                        let base = (offset + i) * ch_count;
                        let l = personal_buf.left[i];
                        let r = personal_buf.right[i];
                        if ch_count == 1 {
                            data[base] = 0.5 * (l + r);
                        } else {
                            data[base] = l;
                            data[base + 1] = r;
                            for extra in 2..ch_count {
                                data[base + extra] = 0.0;
                            }
                        }
                    }

                    // Push per-channel independent output buffers atomically to secondary ASRC streams
                    for (aux_idx, tx) in aux_out_txs.iter_mut().enumerate() {
                        let buf = &aux_bufs[aux_idx];
                        for i in 0..chunk {
                            tx.push_stereo(buf.left[i], buf.right[i]);
                        }
                    }

                    if let Some(tx) = &mut stream_bus_tx {
                        for i in 0..chunk {
                            tx.push_stereo(stream_buf.left[i], stream_buf.right[i]);
                        }
                    }

                    offset += chunk;
                }

                let elapsed_us = t0.elapsed().as_secs_f32() * 1e6;
                let budget_us = (total_frames as f32 / sample_rate as f32) * 1e6;
                let load_pct = if budget_us > 0.0 {
                    (elapsed_us / budget_us) * 100.0
                } else {
                    0.0
                };
                graph.record_telemetry(load_pct, load_pct > 100.0);
            },
            move |_| {
                err_flag.store(true, Ordering::Relaxed);
            },
            None,
        );

        if let Ok(st) = built {
            if st.play().is_ok() {
                let streams = ActiveStreams {
                    _personal_out: Some(st),
                    _aux_outs: aux_out_streams,
                    _stream_out: stream_out_stream,
                    _inputs: input_streams,
                    fallback_stop: None,
                };
                let meta = StreamMeta {
                    sample_rate,
                    active_personal_output: active_personal_name,
                    active_stream_output: active_stream_name,
                    mic_capture_active,
                    device_error,
                };
                return (streams, meta, handle, meter_rx, tap_rx);
            }
        }
    }

    // Software clock fallback if no hardware output device is available
    let (mut fallback_graph, handle, meter_rx, tap_rx) =
        create_mixer_engine_with_tap(48_000, preset);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);
    std::thread::spawn(move || {
        enable_ftz_daz();
        let zeros = [0.0_f32; 256];
        let inputs = [
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
        ];
        let mut pl = [0.0_f32; 256];
        let mut pr = [0.0_f32; 256];
        let mut sl = [0.0_f32; 256];
        let mut sr_b = [0.0_f32; 256];

        while !stop_clone.load(Ordering::Relaxed) {
            let t0 = Instant::now();
            fallback_graph.process_block(&inputs, &mut pl, &mut pr, &mut sl, &mut sr_b);
            let load = (t0.elapsed().as_secs_f32() * 1e6) / (256.0 / 48_000.0 * 1e6) * 100.0;
            fallback_graph.record_telemetry(load, false);
            std::thread::sleep(Duration::from_millis(5));
        }
    });

    let streams = ActiveStreams {
        _personal_out: None,
        _aux_outs: Vec::new(),
        _stream_out: None,
        _inputs: Vec::new(),
        fallback_stop: Some(stop),
    };
    let meta = StreamMeta {
        sample_rate: 48_000,
        active_personal_output: None,
        active_stream_output: None,
        mic_capture_active: false,
        device_error,
    };
    (streams, meta, handle, meter_rx, tap_rx)
}
