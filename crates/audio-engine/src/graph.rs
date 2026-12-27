use std::f32::consts::TAU;

use ringbuf::traits::{Consumer, Producer};
use ringbuf::{HeapCons, HeapProd};

use crate::dsp::biquad::{compute_biquad_coeffs, ParametricEq};
use crate::dsp::chime::ChimeSynth;
use crate::dsp::denoise::MicDenoiser;
use crate::dsp::dynamics::{Compressor, Limiter, NoiseGate};
use crate::dsp::enhancer::ChannelEnhancer;
use crate::dsp::leveler::AutoLeveler;
use crate::dsp::meter::MeterAccumulator;
use crate::dsp::smoother::{
    chatmix_gains, db_to_linear, fader_to_linear, pan_gains, OnePoleSmoother,
};
use crate::dsp::spatial::SpatialProcessor;
use crate::protocol::{
    BusId, ChannelId, EngineCommand, MeterFrame, MicTestAction, MicTestStatus, MixerPreset,
    TestSignalType, NUM_CHANNELS,
};

/// Pre-allocated stereo scratch buffer; never resized on the audio thread.
pub struct AudioBuffer {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl AudioBuffer {
    pub fn new(max_frames: usize) -> Self {
        Self {
            left: vec![0.0; max_frames],
            right: vec![0.0; max_frames],
        }
    }

    #[inline]
    pub fn clear(&mut self, frames: usize) {
        let n = frames.min(self.left.len());
        self.left[..n].fill(0.0);
        self.right[..n].fill(0.0);
    }
}

/// Signal generator for live auditioning & automated testing (zero allocations).
#[derive(Debug, Clone)]
struct SignalGenerator {
    mode: TestSignalType,
    phase: f32,
    phase2: f32,
    phase3: f32,
    rng: u32,
    b0: f32,
    b1: f32,
    b2: f32,
    b3: f32,
    b4: f32,
    b5: f32,
    b6: f32,
}

impl SignalGenerator {
    fn new(seed: u32) -> Self {
        Self {
            mode: TestSignalType::Off,
            phase: 0.0,
            phase2: 0.0,
            phase3: 0.0,
            rng: seed.max(1),
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            b3: 0.0,
            b4: 0.0,
            b5: 0.0,
            b6: 0.0,
        }
    }

    #[inline]
    fn next_white(&mut self) -> f32 {
        // Xorshift32 PRNG -> [-1.0, 1.0]
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        ((x as f32) / (u32::MAX as f32)) * 2.0 - 1.0
    }

    #[inline]
    fn next_sample(&mut self, sample_rate: f32) -> (f32, f32) {
        match self.mode {
            TestSignalType::Off => (0.0, 0.0),
            TestSignalType::Sine440 => {
                let s = (self.phase * TAU).sin() * 0.28;
                self.phase += 440.0 / sample_rate;
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                }
                (s, s)
            }
            TestSignalType::PinkNoise => {
                // Paul Kellet's refined pink noise filter
                let white = self.next_white();
                self.b0 = 0.99886 * self.b0 + white * 0.0555179;
                self.b1 = 0.99332 * self.b1 + white * 0.0750759;
                self.b2 = 0.96900 * self.b2 + white * 0.1538520;
                self.b3 = 0.86650 * self.b3 + white * 0.3104856;
                self.b4 = 0.55000 * self.b4 + white * 0.5329522;
                self.b5 = -0.7616 * self.b5 - white * 0.0168980;
                let pink =
                    (self.b0 + self.b1 + self.b2 + self.b3 + self.b4 + self.b5 + self.b6 + white * 0.5362)
                        * 0.045;
                self.b6 = white * 0.115926;
                (pink, pink)
            }
            TestSignalType::Chord => {
                // Warm A-minor9 chord for rich EQ & compressor auditioning
                let s1 = (self.phase * TAU).sin();
                let s2 = (self.phase2 * TAU).sin();
                let s3 = (self.phase3 * TAU).sin();
                self.phase = (self.phase + 220.0 / sample_rate) % 1.0;
                self.phase2 = (self.phase2 + 261.63 / sample_rate) % 1.0;
                self.phase3 = (self.phase3 + 329.63 / sample_rate) % 1.0;
                let l = (s1 * 0.5 + s2 * 0.35 + s3 * 0.25) * 0.22;
                let r = (s1 * 0.5 + s2 * 0.25 + s3 * 0.35) * 0.22;
                (l, r)
            }
        }
    }
}

/// Per-channel deterministic DSP strip:
/// Input Gain -> Noise Suppression (Mic only) -> Noise Gate -> Parametric EQ -> Compressor -> Limiter -> Pan -> Dual-Bus Faders.
pub struct ChannelStrip {
    pub id: ChannelId,
    input_gain: OnePoleSmoother,
    denoiser: Option<MicDenoiser>,
    gate: NoiseGate,
    eq: ParametricEq,
    enhancer: ChannelEnhancer,
    spatial: SpatialProcessor,
    leveler: AutoLeveler,
    compressor: Compressor,
    limiter: Limiter,
    pan_l: OnePoleSmoother,
    pan_r: OnePoleSmoother,
    personal_fader_pos: f32,
    personal_mute: bool,
    personal_gain: OnePoleSmoother,
    stream_fader_pos: f32,
    stream_mute: bool,
    stream_gain: OnePoleSmoother,
    solo: bool,
    signal_gen: SignalGenerator,
    meter: MeterAccumulator,
}

impl ChannelStrip {
    pub fn new(id: ChannelId, sample_rate: f32) -> Self {
        let is_mic = id == ChannelId::Mic;
        Self {
            id,
            input_gain: OnePoleSmoother::new(1.0, 10.0, sample_rate),
            denoiser: if is_mic {
                Some(MicDenoiser::with_sample_rate(sample_rate))
            } else {
                None
            },
            gate: NoiseGate::new(sample_rate),
            eq: ParametricEq::new(sample_rate),
            enhancer: ChannelEnhancer::new(sample_rate),
            spatial: SpatialProcessor::new(sample_rate),
            leveler: AutoLeveler::new(sample_rate),
            compressor: Compressor::new(sample_rate),
            limiter: Limiter::new(sample_rate),
            pan_l: OnePoleSmoother::new(1.0, 10.0, sample_rate),
            pan_r: OnePoleSmoother::new(1.0, 10.0, sample_rate),
            personal_fader_pos: 0.75,
            personal_mute: is_mic,
            personal_gain: OnePoleSmoother::new(if is_mic { 0.0 } else { 1.0 }, 10.0, sample_rate),
            stream_fader_pos: 0.75,
            stream_mute: false,
            stream_gain: OnePoleSmoother::new(1.0, 10.0, sample_rate),
            solo: false,
            signal_gen: SignalGenerator::new(0xA0D1_0001 + id.index() as u32),
            meter: MeterAccumulator::new(),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.input_gain.set_time_ms(10.0, sample_rate);
        if let Some(denoiser) = &mut self.denoiser {
            denoiser.set_sample_rate(sample_rate);
        }
        self.gate.set_sample_rate(sample_rate);
        self.eq.set_sample_rate(sample_rate);
        self.enhancer.set_sample_rate(sample_rate);
        self.spatial.set_sample_rate(sample_rate);
        self.leveler.set_sample_rate(sample_rate);
        self.compressor.set_sample_rate(sample_rate);
        self.limiter.set_sample_rate(sample_rate);
        self.pan_l.set_time_ms(10.0, sample_rate);
        self.pan_r.set_time_ms(10.0, sample_rate);
        self.personal_gain.set_time_ms(10.0, sample_rate);
        self.stream_gain.set_time_ms(10.0, sample_rate);
    }

    fn update_bus_targets(
        &mut self,
        any_solo: bool,
        chatmix_mult: f32,
        streamer_mode: bool,
        mic_sidetone_fader: f32,
    ) {
        let solo_blocked = any_solo && !self.solo;
        let personal_lin = if self.personal_mute || solo_blocked {
            0.0
        } else if self.id == ChannelId::Mic {
            fader_to_linear(mic_sidetone_fader)
        } else {
            fader_to_linear(self.personal_fader_pos) * chatmix_mult
        };
        self.personal_gain.set_target(personal_lin);

        let stream_lin = if !streamer_mode {
            if self.id == ChannelId::Mic {
                if self.stream_mute || solo_blocked {
                    0.0
                } else {
                    fader_to_linear(self.personal_fader_pos)
                }
            } else {
                personal_lin
            }
        } else if self.stream_mute || solo_blocked {
            0.0
        } else {
            fader_to_linear(self.stream_fader_pos)
        };
        self.stream_gain.set_target(stream_lin);
    }
}

/// Zero-allocation 5-second processed Mic loopback recorder (pre-allocated once on creation).
struct MicTestRecorder {
    buf: Box<[f32]>,
    status: MicTestStatus,
    write_pos: usize,
    recorded_len: usize,
    read_pos: usize,
    fade_samples: usize,
}

impl MicTestRecorder {
    fn new(sample_rate: f32) -> Self {
        let cap = ((sample_rate * 5.0).round() as usize).clamp(40_000, 480_000);
        let fade = ((sample_rate * 0.012).round() as usize).clamp(32, 2048);
        Self {
            buf: vec![0.0_f32; cap].into_boxed_slice(),
            status: MicTestStatus::Idle,
            write_pos: 0,
            recorded_len: 0,
            read_pos: 0,
            fade_samples: fade,
        }
    }

    fn set_sample_rate(&mut self, sample_rate: f32) {
        let cap = ((sample_rate * 5.0).round() as usize).clamp(40_000, 480_000);
        if self.buf.len() != cap {
            self.buf = vec![0.0_f32; cap].into_boxed_slice();
        }
        self.fade_samples = ((sample_rate * 0.012).round() as usize).clamp(32, 2048);
        self.status = MicTestStatus::Idle;
        self.write_pos = 0;
        self.recorded_len = 0;
        self.read_pos = 0;
    }

    #[inline]
    fn handle_action(&mut self, action: MicTestAction) {
        match action {
            MicTestAction::StartRecord => {
                self.status = MicTestStatus::Recording;
                self.write_pos = 0;
                self.recorded_len = 0;
                self.read_pos = 0;
            }
            MicTestAction::PlayLoop => {
                if self.status == MicTestStatus::Recording {
                    self.recorded_len = self.write_pos;
                }
                if self.recorded_len > 256 {
                    self.status = MicTestStatus::Playing;
                    self.read_pos = 0;
                } else {
                    self.status = MicTestStatus::Idle;
                }
            }
            MicTestAction::Stop => {
                self.status = MicTestStatus::Idle;
                self.read_pos = 0;
            }
        }
    }

    /// Record a post-DSP mono mic sample when Recording, or return the looped playback sample when Playing.
    #[inline]
    fn process_sample(&mut self, mic_mono: f32) -> f32 {
        match self.status {
            MicTestStatus::Idle => 0.0,
            MicTestStatus::Recording => {
                if self.write_pos < self.buf.len() {
                    self.buf[self.write_pos] = mic_mono;
                    self.write_pos += 1;
                    self.recorded_len = self.write_pos;
                }
                if self.write_pos >= self.buf.len() {
                    self.status = MicTestStatus::Playing;
                    self.read_pos = 0;
                }
                0.0
            }
            MicTestStatus::Playing => {
                if self.recorded_len == 0 {
                    self.status = MicTestStatus::Idle;
                    return 0.0;
                }
                let idx = self.read_pos;
                let mut s = self.buf[idx];
                // Smooth 12 ms fade-in / fade-out at loop boundary so looping never clicks
                let fade = self.fade_samples.min(self.recorded_len / 4).max(1);
                if idx < fade {
                    s *= idx as f32 / fade as f32;
                } else if idx + fade >= self.recorded_len {
                    s *= (self.recorded_len - idx) as f32 / fade as f32;
                }
                self.read_pos += 1;
                if self.read_pos >= self.recorded_len {
                    self.read_pos = 0;
                }
                s
            }
        }
    }

    #[inline]
    fn progress(&self) -> f32 {
        match self.status {
            MicTestStatus::Idle => 0.0,
            MicTestStatus::Recording => {
                if self.buf.is_empty() {
                    0.0
                } else {
                    (self.write_pos as f32 / self.buf.len() as f32).clamp(0.0, 1.0)
                }
            }
            MicTestStatus::Playing => {
                if self.recorded_len == 0 {
                    0.0
                } else {
                    (self.read_pos as f32 / self.recorded_len as f32).clamp(0.0, 1.0)
                }
            }
        }
    }
}

/// Fixed-topology real-time audio mixer graph.
/// All buffers and DSP objects are allocated once on creation; `process_block` is strictly
/// lock-free and allocation-free.
pub struct MixerGraph {
    sample_rate: f32,
    channels: [ChannelStrip; NUM_CHANNELS],
    streamer_mode: bool,
    chatmix: f32,
    personal_master_fader: f32,
    personal_master_mute: bool,
    personal_master_gain: OnePoleSmoother,
    personal_master_limiter: Limiter,
    personal_master_meter: MeterAccumulator,
    stream_master_fader: f32,
    stream_master_mute: bool,
    stream_master_gain: OnePoleSmoother,
    stream_master_limiter: Limiter,
    stream_master_meter: MeterAccumulator,
    meter_frame_counter: u32,
    meter_interval_frames: u32,
    xrun_count: u64,
    last_load_pct: f32,
    selected_channel: usize,
    mic_sidetone_fader: f32,
    chime: ChimeSynth,
    mic_test: MicTestRecorder,
    duck_media_gain: OnePoleSmoother,
    duck_game_gain: OnePoleSmoother,
    cmd_rx: Option<HeapCons<EngineCommand>>,
    meter_tx: Option<HeapProd<MeterFrame>>,
    tap_tx: Option<HeapProd<[f32; 5]>>,
}

impl MixerGraph {
    pub fn new(
        sample_rate: u32,
        preset: &MixerPreset,
        cmd_rx: Option<HeapCons<EngineCommand>>,
        meter_tx: Option<HeapProd<MeterFrame>>,
    ) -> Self {
        let sr = sample_rate.max(8000) as f32;
        let channels = core::array::from_fn(|i| ChannelStrip::new(ChannelId::ALL[i], sr));
        let mut graph = Self {
            sample_rate: sr,
            channels,
            streamer_mode: preset.streamer_mode,
            chatmix: preset.chatmix,
            personal_master_fader: preset.personal_master_fader,
            personal_master_mute: preset.personal_master_mute,
            personal_master_gain: OnePoleSmoother::new(1.0, 10.0, sr),
            personal_master_limiter: Limiter::new(sr),
            personal_master_meter: MeterAccumulator::new(),
            stream_master_fader: preset.stream_master_fader,
            stream_master_mute: preset.stream_master_mute,
            stream_master_gain: OnePoleSmoother::new(1.0, 10.0, sr),
            stream_master_limiter: Limiter::new(sr),
            stream_master_meter: MeterAccumulator::new(),
            meter_frame_counter: 0,
            // Emit meter frames at ~60 Hz (800 samples at 48 kHz)
            meter_interval_frames: (sr / 60.0).round().max(128.0) as u32,
            xrun_count: 0,
            last_load_pct: 0.0,
            selected_channel: 0,
            mic_sidetone_fader: preset.mic_sidetone_gain.clamp(0.0, 1.0),
            chime: ChimeSynth::new(sr),
            mic_test: MicTestRecorder::new(sr),
            duck_media_gain: OnePoleSmoother::new(1.0, 25.0, sr),
            duck_game_gain: OnePoleSmoother::new(1.0, 25.0, sr),
            cmd_rx,
            meter_tx,
            tap_tx: None,
        };
        graph.apply_preset_immediate(preset);
        graph
    }

    /// Attach an optional lock-free SPSC sample tap for non-RT FFT spectrum & LUFS analysis.
    /// Must be called on the control thread before starting the audio stream.
    pub fn set_analysis_tap(&mut self, tap_tx: HeapProd<[f32; 5]>) {
        self.tap_tx = Some(tap_tx);
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(8000) as f32;
        self.sample_rate = sr;
        self.meter_interval_frames = (sr / 60.0).round().max(128.0) as u32;
        for ch in &mut self.channels {
            ch.set_sample_rate(sr);
        }
        self.personal_master_gain.set_time_ms(10.0, sr);
        self.personal_master_limiter.set_sample_rate(sr);
        self.stream_master_gain.set_time_ms(10.0, sr);
        self.stream_master_limiter.set_sample_rate(sr);
        self.duck_media_gain.set_time_ms(25.0, sr);
        self.duck_game_gain.set_time_ms(25.0, sr);
        self.chime.set_sample_rate(sr);
        self.mic_test.set_sample_rate(sr);
    }

    pub fn apply_preset_immediate(&mut self, preset: &MixerPreset) {
        self.streamer_mode = preset.streamer_mode;
        self.chatmix = preset.chatmix.clamp(-1.0, 1.0);
        self.personal_master_fader = preset.personal_master_fader.clamp(0.0, 1.0);
        self.personal_master_mute = preset.personal_master_mute;
        self.stream_master_fader = preset.stream_master_fader.clamp(0.0, 1.0);
        self.stream_master_mute = preset.stream_master_mute;
        self.mic_sidetone_fader = preset.mic_sidetone_gain.clamp(0.0, 1.0);

        for (i, st) in preset.channels.iter().enumerate() {
            let strip = &mut self.channels[i];
            strip.input_gain.snap(db_to_linear(st.input_gain_db.clamp(-24.0, 24.0)));
            if let Some(d) = &mut strip.denoiser {
                d.set_config(st.denoise);
            }
            strip.gate.set_config(st.gate);
            strip.eq.enabled = st.eq_enabled;
            for (b_idx, band) in st.eq_bands.iter().enumerate() {
                let coeffs = compute_biquad_coeffs(band, self.sample_rate);
                strip.eq.snap_band(b_idx, band.enabled, coeffs);
            }
            strip.enhancer.set_config(st.enhancer);
            strip.spatial.set_config(st.spatial);
            strip.leveler.set_config(st.leveler);
            strip.compressor.set_config(st.compressor);
            strip.limiter.set_config(st.limiter);
            let (pl, pr) = pan_gains(st.pan);
            strip.pan_l.snap(pl);
            strip.pan_r.snap(pr);
            strip.personal_fader_pos = st.personal_fader.clamp(0.0, 1.0);
            strip.personal_mute = st.personal_mute;
            strip.stream_fader_pos = st.stream_fader.clamp(0.0, 1.0);
            strip.stream_mute = st.stream_mute;
            strip.solo = st.solo;
            strip.signal_gen.mode = st.test_signal;
        }
        self.refresh_all_gains();
    }

    #[inline]
    fn refresh_all_gains(&mut self) {
        let any_solo = self.channels.iter().any(|c| c.solo);
        let (game_cm, chat_cm) = chatmix_gains(self.chatmix);

        for ch in &mut self.channels {
            let cm = match ch.id {
                ChannelId::Game => game_cm,
                ChannelId::Chat => chat_cm,
                _ => 1.0,
            };
            ch.update_bus_targets(any_solo, cm, self.streamer_mode, self.mic_sidetone_fader);
        }

        let pm = if self.personal_master_mute {
            0.0
        } else {
            fader_to_linear(self.personal_master_fader)
        };
        self.personal_master_gain.set_target(pm);

        let sm = if self.stream_master_mute {
            0.0
        } else {
            fader_to_linear(self.stream_master_fader)
        };
        self.stream_master_gain.set_target(sm);
    }

    /// Apply a single real-time command (wait-free, zero alloc).
    #[inline]
    pub fn apply_command(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::SetInputGain { ch, db } => {
                self.channels[ch.index()]
                    .input_gain
                    .set_target(db_to_linear(db.clamp(-24.0, 24.0)));
            }
            EngineCommand::SetBusFader { ch, bus, fader } => {
                let strip = &mut self.channels[ch.index()];
                match bus {
                    BusId::Personal => strip.personal_fader_pos = fader.clamp(0.0, 1.0),
                    BusId::Stream => strip.stream_fader_pos = fader.clamp(0.0, 1.0),
                }
                self.refresh_all_gains();
            }
            EngineCommand::SetBusMute { ch, bus, muted } => {
                let strip = &mut self.channels[ch.index()];
                match bus {
                    BusId::Personal => strip.personal_mute = muted,
                    BusId::Stream => strip.stream_mute = muted,
                }
                self.refresh_all_gains();
            }
            EngineCommand::SetPan { ch, pan } => {
                let (pl, pr) = pan_gains(pan);
                let strip = &mut self.channels[ch.index()];
                strip.pan_l.set_target(pl);
                strip.pan_r.set_target(pr);
            }
            EngineCommand::SetSolo { ch, solo } => {
                self.channels[ch.index()].solo = solo;
                self.refresh_all_gains();
            }
            EngineCommand::SetMasterFader { bus, fader } => {
                match bus {
                    BusId::Personal => self.personal_master_fader = fader.clamp(0.0, 1.0),
                    BusId::Stream => self.stream_master_fader = fader.clamp(0.0, 1.0),
                }
                self.refresh_all_gains();
            }
            EngineCommand::SetMasterMute { bus, muted } => {
                match bus {
                    BusId::Personal => self.personal_master_mute = muted,
                    BusId::Stream => self.stream_master_mute = muted,
                }
                self.refresh_all_gains();
            }
            EngineCommand::SetChatMix { value } => {
                self.chatmix = value.clamp(-1.0, 1.0);
                self.refresh_all_gains();
            }
            EngineCommand::SetStreamerMode { enabled } => {
                self.streamer_mode = enabled;
                self.refresh_all_gains();
            }
            EngineCommand::SetEqEnabled { ch, enabled } => {
                self.channels[ch.index()].eq.enabled = enabled;
            }
            EngineCommand::SetEqBand {
                ch,
                band,
                enabled,
                coeffs,
            } => {
                self.channels[ch.index()].eq.set_band(band, enabled, coeffs);
            }
            EngineCommand::SetGate { ch, config } => {
                self.channels[ch.index()].gate.set_config(config);
            }
            EngineCommand::SetCompressor { ch, config } => {
                self.channels[ch.index()].compressor.set_config(config);
            }
            EngineCommand::SetLimiter { ch, config } => {
                self.channels[ch.index()].limiter.set_config(config);
            }
            EngineCommand::SetDenoise { ch, config } => {
                if let Some(d) = &mut self.channels[ch.index()].denoiser {
                    d.set_config(config);
                }
            }
            EngineCommand::SetTestSignal { ch, signal } => {
                self.channels[ch.index()].signal_gen.mode = signal;
            }
            EngineCommand::SetSelectedChannel { ch } => {
                self.selected_channel = ch.index();
            }
            EngineCommand::SetEnhancer { ch, config } => {
                self.channels[ch.index()].enhancer.set_config(config);
            }
            EngineCommand::SetSpatial { ch, config } => {
                self.channels[ch.index()].spatial.set_config(config);
            }
            EngineCommand::SetLeveler { ch, config } => {
                self.channels[ch.index()].leveler.set_config(config);
            }
            EngineCommand::SetDuckingGain {
                media_gain,
                game_gain,
            } => {
                self.duck_media_gain.set_target(media_gain.clamp(0.05, 1.0));
                self.duck_game_gain.set_target(game_gain.clamp(0.05, 1.0));
            }
            EngineCommand::PlayChime { kind, volume } => {
                self.chime.trigger(kind, volume);
            }
            EngineCommand::MicTest(action) => {
                self.mic_test.handle_action(action);
            }
            EngineCommand::SetMicSidetoneGain { gain } => {
                self.mic_sidetone_fader = gain.clamp(0.0, 1.0);
                self.refresh_all_gains();
            }
        }
    }

    #[inline]
    pub fn drain_commands(&mut self) {
        if let Some(mut rx) = self.cmd_rx.take() {
            while let Some(cmd) = rx.try_pop() {
                self.apply_command(cmd);
            }
            self.cmd_rx = Some(rx);
        }
    }

    #[inline]
    pub fn record_telemetry(&mut self, load_pct: f32, deadline_exceeded: bool) {
        self.last_load_pct = self.last_load_pct * 0.85 + load_pct * 0.15;
        if deadline_exceeded {
            self.xrun_count = self.xrun_count.saturating_add(1);
        }
    }

    /// Core real-time audio processing block:
    /// - `channel_inputs`: 5 stereo input slices `(left, right)` of length `frames`
    /// - `personal_out_l/r`: Personal Mix output bus (primary device)
    /// - `stream_out_l/r`: Stream Mix output bus
    ///
    /// Strictly ZERO heap allocations, ZERO locks, ZERO syscalls/I/O.
    #[inline]
    pub fn process_block(
        &mut self,
        channel_inputs: &[(&[f32], &[f32]); NUM_CHANNELS],
        personal_out_l: &mut [f32],
        personal_out_r: &mut [f32],
        stream_out_l: &mut [f32],
        stream_out_r: &mut [f32],
    ) {
        self.process_block_routed(
            channel_inputs,
            &[0; NUM_CHANNELS],
            personal_out_l,
            personal_out_r,
            &mut [],
            stream_out_l,
            stream_out_r,
        );
    }

    /// Extended real-time processing block supporting per-channel independent output devices:
    /// - `channel_output_bus[ch] == 0` sums into the primary `personal_out_l/r` bus.
    /// - `channel_output_bus[ch] == k` (1..=aux_outs.len()) sums into `aux_outs[k - 1]`.
    /// Strictly ZERO heap allocations, ZERO locks, ZERO syscalls/I/O.
    #[inline]
    pub fn process_block_routed(
        &mut self,
        channel_inputs: &[(&[f32], &[f32]); NUM_CHANNELS],
        channel_output_bus: &[u8; NUM_CHANNELS],
        personal_out_l: &mut [f32],
        personal_out_r: &mut [f32],
        aux_outs: &mut [AudioBuffer],
        stream_out_l: &mut [f32],
        stream_out_r: &mut [f32],
    ) {
        self.drain_commands();

        let frames = personal_out_l
            .len()
            .min(personal_out_r.len())
            .min(stream_out_l.len())
            .min(stream_out_r.len());

        let sr = self.sample_rate;
        let num_aux = aux_outs.len();
        for buf in aux_outs.iter_mut() {
            buf.clear(frames);
        }

        for i in 0..frames {
            let mut sum_personal_l = 0.0_f32;
            let mut sum_personal_r = 0.0_f32;
            let mut sum_stream_l = 0.0_f32;
            let mut sum_stream_r = 0.0_f32;
            let mut tap_sel_mono = 0.0_f32;
            let mut tap_mic_l = 0.0_f32;
            let mut tap_mic_r = 0.0_f32;
            let mut mic_test_s = 0.0_f32;
            let duck_media = self.duck_media_gain.next_sample();
            let duck_game = self.duck_game_gain.next_sample();

            for ch_idx in 0..NUM_CHANNELS {
                let (in_l_slice, in_r_slice) = channel_inputs[ch_idx];
                let ch = &mut self.channels[ch_idx];

                let (gen_l, gen_r) = ch.signal_gen.next_sample(sr);
                let raw_l = in_l_slice.get(i).copied().unwrap_or(0.0);
                let raw_r = in_r_slice.get(i).copied().unwrap_or(0.0);
                let mut l = (if raw_l.is_finite() { raw_l } else { 0.0 }) + gen_l;
                let mut r = (if raw_r.is_finite() { raw_r } else { 0.0 }) + gen_r;

                // 1. Input Gain
                let in_g = ch.input_gain.next_sample();
                l *= in_g;
                r *= in_g;

                // 2. Noise Suppression (Mic only, RNNoise)
                if let Some(denoiser) = &mut ch.denoiser {
                    (l, r) = denoiser.process_sample(l, r);
                }

                // 3. Noise Gate
                (l, r) = ch.gate.process_sample(l, r);

                // 4. Parametric EQ (10-band Biquad TDF-II)
                (l, r) = ch.eq.process_sample(l, r);

                // 4b. De-Esser / Bass Enhancer / Stereo Width
                (l, r) = ch.enhancer.process_sample(l, r);

                if ch_idx == self.selected_channel {
                    tap_sel_mono = 0.5 * (l + r);
                }

                // 4c. Headphone Spatial Audio (Binaural Crossfeed & Virtual Stage; bypass when OFF)
                if ch_idx != ChannelId::Mic.index() {
                    (l, r) = ch.spatial.process_sample(l, r);
                }

                // 4d. Auto-Leveler (RMS AGC with noise-floor freeze)
                (l, r) = ch.leveler.process_sample(l, r);

                // 5. Compressor
                (l, r) = ch.compressor.process_sample(l, r);

                // 6. Brickwall Limiter
                (l, r) = ch.limiter.process_sample(l, r);

                if ch_idx == ChannelId::Mic.index() {
                    let mic_post_dsp_mono = 0.5 * (l + r);
                    mic_test_s = self.mic_test.process_sample(mic_post_dsp_mono);
                    if self.mic_test.status == MicTestStatus::Playing
                        && self.selected_channel == ch_idx
                    {
                        tap_sel_mono += mic_test_s;
                    }
                }

                // 7. Pan
                let pl = ch.pan_l.next_sample();
                let pr = ch.pan_r.next_sample();
                let panned_l = l * pl;
                let panned_r = r * pr;

                // 8. Dual-Bus Output Faders (Personal + Stream) + Auto-Ducking multiplier
                let duck_mult = if ch_idx == ChannelId::Media.index() {
                    duck_media
                } else if ch_idx == ChannelId::Game.index() {
                    duck_game
                } else {
                    1.0
                };
                let p_gain = ch.personal_gain.next_sample() * duck_mult;
                let s_gain = ch.stream_gain.next_sample() * duck_mult;

                let post_p_l = panned_l * p_gain;
                let post_p_r = panned_r * p_gain;
                let post_s_l = panned_l * s_gain;
                let post_s_r = panned_r * s_gain;

                // Meter reflects audible strip level:
                // - For Mic: always show processed voice level (independent of MON sidetone gain),
                //   plus any active 5s Mic Test loopback playback so VU, LUFS, RTA & Mic Check match what you hear.
                let (meter_l, meter_r) = if ch_idx == ChannelId::Mic.index() {
                    let base = if ch.stream_mute {
                        (0.0, 0.0)
                    } else if self.streamer_mode {
                        (post_s_l, post_s_r)
                    } else {
                        let mic_g = fader_to_linear(ch.personal_fader_pos);
                        (panned_l * mic_g, panned_r * mic_g)
                    };
                    if self.mic_test.status == MicTestStatus::Playing {
                        (base.0 + mic_test_s, base.1 + mic_test_s)
                    } else {
                        base
                    }
                } else if ch.personal_mute && !ch.stream_mute {
                    (post_s_l, post_s_r)
                } else {
                    (post_p_l, post_p_r)
                };
                ch.meter.push(
                    meter_l,
                    meter_r,
                    ch.compressor.gain_reduction_db(),
                    ch.leveler.current_gain_db(),
                    ch.gate.is_open(),
                );
                if ch_idx == ChannelId::Mic.index() {
                    tap_mic_l = meter_l;
                    tap_mic_r = meter_r;
                }

                let bus_idx = channel_output_bus[ch_idx] as usize;
                if bus_idx > 0 && bus_idx <= num_aux {
                    aux_outs[bus_idx - 1].left[i] += post_p_l;
                    aux_outs[bus_idx - 1].right[i] += post_p_r;
                } else {
                    sum_personal_l += post_p_l;
                    sum_personal_r += post_p_r;
                }
                sum_stream_l += post_s_l;
                sum_stream_r += post_s_r;
            }

            // Personal Master Bus (applies master gain to primary + any independent per-channel output buses)
            let chime_s = self.chime.next_sample();
            let pm_g = self.personal_master_gain.next_sample();
            let (out_pl, out_pr) = self.personal_master_limiter.process_sample(
                sum_personal_l * pm_g + mic_test_s + chime_s,
                sum_personal_r * pm_g + mic_test_s + chime_s,
            );
            personal_out_l[i] = out_pl;
            personal_out_r[i] = out_pr;
            self.personal_master_meter
                .push(out_pl, out_pr, 0.0, 0.0, true);

            for buf in aux_outs.iter_mut() {
                buf.left[i] = (buf.left[i] * pm_g + chime_s).clamp(-1.0, 1.0);
                buf.right[i] = (buf.right[i] * pm_g + chime_s).clamp(-1.0, 1.0);
            }

            // Stream Master Bus (never carries local chimes or mic test loopback)
            let sm_g = self.stream_master_gain.next_sample();
            let (out_sl, out_sr) = self
                .stream_master_limiter
                .process_sample(sum_stream_l * sm_g, sum_stream_r * sm_g);
            stream_out_l[i] = out_sl;
            stream_out_r[i] = out_sr;
            self.stream_master_meter
                .push(out_sl, out_sr, 0.0, 0.0, true);

            // Lock-free non-blocking push to non-RT FFT/LUFS worker (zero allocs, drops if full)
            if let Some(tap) = &mut self.tap_tx {
                let _ = tap.try_push([tap_sel_mono, tap_mic_l, tap_mic_r, out_pl, out_pr]);
            }

            // Publish meter frame at ~60 Hz (never per audio buffer)
            self.meter_frame_counter += 1;
            if self.meter_frame_counter >= self.meter_interval_frames {
                self.meter_frame_counter = 0;
                if let Some(tx) = &mut self.meter_tx {
                    let frame = MeterFrame {
                        channels: core::array::from_fn(|idx| self.channels[idx].meter.take_snapshot()),
                        personal_master: self.personal_master_meter.take_snapshot(),
                        stream_master: self.stream_master_meter.take_snapshot(),
                        master_lufs: -96.0,
                        mic_lufs: -96.0,
                        ducking_active: false,
                        ducking_db: 0.0,
                        mic_test_status: self.mic_test.status,
                        mic_test_progress: self.mic_test.progress(),
                        callback_load_pct: self.last_load_pct,
                        xrun_count: self.xrun_count,
                        sample_rate: self.sample_rate as u32,
                        buffer_frames: frames as u32,
                    };
                    let _ = tx.try_push(frame);
                }
            }
        }
    }
}
