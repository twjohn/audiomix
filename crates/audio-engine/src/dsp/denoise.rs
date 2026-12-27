use nnnoiseless::{DenoiseState, FRAME_SIZE};

use crate::protocol::DenoiseConfig;

const RNNOISE_RATE: f64 = 48_000.0;
const OUT_RING_CAP: usize = 2048;

/// Real-time safe RNNoise wrapper (`nnnoiseless`) for Microphone noise suppression.
/// All buffers and RNNoise neural network state are pre-allocated once during initialization;
/// `process_sample` performs ZERO heap allocations.
///
/// Because RNNoise is strictly trained at 48,000 Hz (480-sample 10 ms frames), whenever the
/// mixer runs at another primary output rate (e.g. 44.1 kHz, 96 kHz, 192 kHz), `MicDenoiser`
/// automatically converts to/from 48 kHz internally using zero-allocation linear resampling
/// with simple 1-pole anti-alias filtering.
pub struct MicDenoiser {
    config: DenoiseConfig,
    sample_rate: f64,
    state: Box<DenoiseState<'static>>,
    in_buf: [f32; FRAME_SIZE],
    out_buf: [f32; FRAME_SIZE],
    dry_buf: [f32; FRAME_SIZE],
    pos: usize,
    // Internal 48 kHz conversion state (used only when sample_rate != 48_000)
    down_phase: f64,
    prev_in: f32,
    aa_in: f32,
    aa_out: f32,
    aa_coeff: f32,
    out_ring: [f32; OUT_RING_CAP],
    out_r: usize,
    out_w: usize,
    out_len: usize,
    up_phase: f64,
    up_prev: f32,
    up_curr: f32,
    up_primed: bool,
}

impl MicDenoiser {
    pub fn new() -> Self {
        Self::with_sample_rate(48_000.0)
    }

    pub fn with_sample_rate(sample_rate: f32) -> Self {
        let mut s = Self {
            config: DenoiseConfig::default(),
            sample_rate: 48_000.0,
            state: DenoiseState::new(),
            in_buf: [0.0; FRAME_SIZE],
            out_buf: [0.0; FRAME_SIZE],
            dry_buf: [0.0; FRAME_SIZE],
            pos: 0,
            down_phase: 0.0,
            prev_in: 0.0,
            aa_in: 0.0,
            aa_out: 0.0,
            aa_coeff: 0.5,
            out_ring: [0.0; OUT_RING_CAP],
            out_r: 0,
            out_w: 0,
            out_len: 0,
            up_phase: 0.0,
            up_prev: 0.0,
            up_curr: 0.0,
            up_primed: false,
        };
        s.set_sample_rate(sample_rate);
        s
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let sr = (sample_rate as f64).max(8_000.0);
        if (sr - self.sample_rate).abs() < 1.0 {
            return;
        }
        self.sample_rate = sr;
        // 1-pole low-pass around 18 kHz for anti-alias / reconstruction when sr > 48 kHz
        let fc = 18_000.0_f64.min(0.42 * sr);
        let alpha = 1.0 - (-2.0 * std::f64::consts::PI * fc / sr).exp();
        self.aa_coeff = alpha.clamp(0.05, 1.0) as f32;
        self.pos = 0;
        self.down_phase = 0.0;
        self.prev_in = 0.0;
        self.aa_in = 0.0;
        self.aa_out = 0.0;
        self.out_r = 0;
        self.out_w = 0;
        self.out_len = 0;
        self.up_phase = 0.0;
        self.up_prev = 0.0;
        self.up_curr = 0.0;
        self.up_primed = false;
    }

    pub fn set_config(&mut self, config: DenoiseConfig) {
        self.config = config;
    }

    #[inline]
    fn step_48k(&mut self, mono_48k: f32) -> f32 {
        self.in_buf[self.pos] = mono_48k * 32767.0;
        let dry_delayed = self.dry_buf[self.pos];
        self.dry_buf[self.pos] = mono_48k;
        let wet = self.out_buf[self.pos] * (1.0 / 32767.0);
        self.pos += 1;

        if self.pos >= FRAME_SIZE {
            self.state.process_frame(&mut self.out_buf, &self.in_buf);
            self.pos = 0;
        }

        let strength = self.config.strength.clamp(0.0, 1.0);
        dry_delayed * (1.0 - strength) + wet * strength
    }

    #[inline]
    fn push_48k_out(&mut self, s: f32) {
        if self.out_len >= OUT_RING_CAP {
            self.out_r = (self.out_r + 1) % OUT_RING_CAP;
            self.out_len -= 1;
        }
        self.out_ring[self.out_w] = s;
        self.out_w = (self.out_w + 1) % OUT_RING_CAP;
        self.out_len += 1;
    }

    #[inline]
    fn pop_48k_out(&mut self) -> Option<f32> {
        if self.out_len == 0 {
            return None;
        }
        let s = self.out_ring[self.out_r];
        self.out_r = (self.out_r + 1) % OUT_RING_CAP;
        self.out_len -= 1;
        Some(s)
    }

    /// Process a stereo sample pair (Mic is treated as mono sum for RNNoise, output blended wet/dry).
    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.config.enabled {
            return (l, r);
        }

        let mono = 0.5 * (l + r);
        if (self.sample_rate - RNNOISE_RATE).abs() < 1.0 {
            let out = self.step_48k(mono);
            return (out, out);
        }

        // Anti-alias filter before downsampling when primary rate > 48 kHz
        let filt_in = if self.sample_rate > RNNOISE_RATE {
            self.aa_in += self.aa_coeff * (mono - self.aa_in);
            self.aa_in
        } else {
            mono
        };

        // Advance phase in 48 kHz output ticks per host sample
        let ratio = RNNOISE_RATE / self.sample_rate;
        self.down_phase += ratio;
        while self.down_phase >= 1.0 {
            self.down_phase -= 1.0;
            let t = (1.0 - (self.down_phase / ratio)).clamp(0.0, 1.0) as f32;
            let s48 = self.prev_in + (filt_in - self.prev_in) * t;
            let processed = self.step_48k(s48);
            self.push_48k_out(processed);
        }
        self.prev_in = filt_in;

        // Resample 48 kHz denoised stream back to host sample_rate
        if !self.up_primed {
            if self.out_len < 4 {
                return (0.0, 0.0);
            }
            self.up_prev = self.pop_48k_out().unwrap_or(0.0);
            self.up_curr = self.pop_48k_out().unwrap_or(self.up_prev);
            self.up_phase = 0.0;
            self.up_primed = true;
        }

        let mut out = self.up_prev + (self.up_curr - self.up_prev) * (self.up_phase as f32);
        self.up_phase += ratio;
        while self.up_phase >= 1.0 {
            self.up_phase -= 1.0;
            self.up_prev = self.up_curr;
            if let Some(next) = self.pop_48k_out() {
                self.up_curr = next;
            }
        }

        if self.sample_rate > RNNOISE_RATE {
            self.aa_out += self.aa_coeff * (out - self.aa_out);
            out = self.aa_out;
        }
        (out, out)
    }
}

impl Default for MicDenoiser {
    fn default() -> Self {
        Self::new()
    }
}
