use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use deep_filter_rt::tract::{DfParams, DfTract, RuntimeParams};
use ndarray::Array2;
use nnnoiseless::{DenoiseState, FRAME_SIZE};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use crate::protocol::{DenoiseConfig, DenoiseEngine};

const AI_RATE: f64 = 48_000.0;
const OUT_RING_CAP: usize = 2048;
const DF_RING_CAP: usize = 8192;
const DF_HOP: usize = 480; // 10 ms at 48 kHz
const DF_CROSSFADE_SAMPLES: f32 = 480.0; // 10 ms smooth handover

/// Map 0.0..=1.0 UI strength slider to DeepFilterNet3 attenuation limit (dB) and post-filter beta.
/// - 0% -> 0 dB (pass-through)
/// - 50% -> 26 dB + gentle post-filter (0.02)
/// - 85% -> 45 dB + post-filter (0.02)
/// - 95%..100% -> unlimited (100 dB) + stronger post-filter (0.04) for video/music rejection
#[inline]
fn df_params_from_strength(strength: f32) -> (f32, f32) {
    let s = strength.clamp(0.0, 1.0);
    let atten_db = if s >= 0.95 {
        100.0
    } else if s <= 0.01 {
        0.0
    } else {
        (s / 0.95) * 50.0
    };
    let pf_beta = if s >= 0.90 {
        0.04
    } else if s >= 0.45 {
        0.02
    } else if s > 0.05 {
        0.01
    } else {
        0.0
    };
    (atten_db, pf_beta)
}

/// Real-time safe dual-engine AI Microphone Denoiser supporting:
/// - **DeepFilterNet3** (`deep-filter-rt` via pure-Rust `tract-onnx`) running on a dedicated,
///   lazy-loaded background worker thread connected via lock-free SPSC ring buffers so the RT
///   audio callback performs **ZERO heap allocations** and **ZERO blocking locks**.
/// - **RNNoise** (`nnnoiseless`) running inline at ultra-low 10 ms latency (and acting as a
///   seamless zero-gap fallback during DeepFilterNet3's ~200 ms first-time model warm-up).
///
/// Both models operate natively at 48,000 Hz (480-sample 10 ms frames). Whenever the mixer runs
/// at another host sample rate (e.g. 44.1 kHz, 96 kHz, 192 kHz), `MicDenoiser` automatically
/// resamples to/from 48 kHz internally using zero-allocation linear interpolation + anti-alias
/// filtering.
pub struct MicDenoiser {
    config: DenoiseConfig,
    sample_rate: f64,
    // Inline RNNoise state (always ready, 0 alloc in process_sample)
    rnnoise_state: Box<DenoiseState<'static>>,
    rn_in_buf: [f32; FRAME_SIZE],
    rn_out_buf: [f32; FRAME_SIZE],
    rn_dry_buf: [f32; FRAME_SIZE],
    rn_pos: usize,
    // Lock-free SPSC bridge to the dedicated DeepFilterNet3 worker thread
    df_in_tx: HeapProd<f32>,
    df_out_rx: HeapCons<f32>,
    df_active: Arc<AtomicBool>,
    df_ready: Arc<AtomicBool>,
    df_strength_bits: Arc<AtomicU32>,
    df_shutdown: Arc<AtomicBool>,
    df_worker: Option<JoinHandle<()>>,
    df_primed: bool,
    df_mix: f32,
    df_last_out: f32,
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
        let (df_in_tx, df_in_rx) = HeapRb::<f32>::new(DF_RING_CAP).split();
        let (df_out_tx, df_out_rx) = HeapRb::<f32>::new(DF_RING_CAP).split();

        let df_active = Arc::new(AtomicBool::new(false));
        let df_ready = Arc::new(AtomicBool::new(false));
        let df_strength_bits = Arc::new(AtomicU32::new(0.85_f32.to_bits()));
        let df_shutdown = Arc::new(AtomicBool::new(false));

        let worker_active = Arc::clone(&df_active);
        let worker_ready = Arc::clone(&df_ready);
        let worker_strength = Arc::clone(&df_strength_bits);
        let worker_shutdown = Arc::clone(&df_shutdown);

        let df_worker = thread::Builder::new()
            .name("audiomix-dfnet3".to_string())
            .spawn(move || {
                Self::run_df_worker(
                    df_in_rx,
                    df_out_tx,
                    worker_active,
                    worker_ready,
                    worker_strength,
                    worker_shutdown,
                );
            })
            .ok();

        let mut s = Self {
            config: DenoiseConfig::default(),
            sample_rate: 48_000.0,
            rnnoise_state: DenoiseState::new(),
            rn_in_buf: [0.0; FRAME_SIZE],
            rn_out_buf: [0.0; FRAME_SIZE],
            rn_dry_buf: [0.0; FRAME_SIZE],
            rn_pos: 0,
            df_in_tx,
            df_out_rx,
            df_active,
            df_ready,
            df_strength_bits,
            df_shutdown,
            df_worker,
            df_primed: false,
            df_mix: 0.0,
            df_last_out: 0.0,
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

    fn run_df_worker(
        mut in_rx: HeapCons<f32>,
        mut out_tx: HeapProd<f32>,
        active: Arc<AtomicBool>,
        ready: Arc<AtomicBool>,
        strength_bits: Arc<AtomicU32>,
        shutdown: Arc<AtomicBool>,
    ) {
        let mut model: Option<DfTract> = None;
        let mut noisy = Array2::<f32>::zeros((1, DF_HOP));
        let mut enhanced = Array2::<f32>::zeros((1, DF_HOP));
        let mut frame_pos: usize = 0;
        let mut last_atten_db: f32 = -1.0;
        let mut last_pf_beta: f32 = -1.0;
        let mut was_active = false;
        let mut load_failed = false;

        while !shutdown.load(Ordering::Acquire) {
            if !active.load(Ordering::Acquire) || load_failed {
                if was_active {
                    while in_rx.try_pop().is_some() {}
                    frame_pos = 0;
                    was_active = false;
                }
                thread::sleep(Duration::from_millis(20));
                continue;
            }

            if model.is_none() {
                let init_strength = f32::from_bits(strength_bits.load(Ordering::Relaxed));
                let (atten_db, pf_beta) = df_params_from_strength(init_strength);
                let rp = RuntimeParams::default()
                    .with_atten_lim(atten_db)
                    .with_post_filter(pf_beta);
                match DfTract::new(DfParams::default(), &rp) {
                    Ok(m) => {
                        last_atten_db = atten_db;
                        last_pf_beta = pf_beta;
                        model = Some(m);
                        ready.store(true, Ordering::Release);
                    }
                    Err(_) => {
                        load_failed = true;
                        ready.store(false, Ordering::Release);
                        continue;
                    }
                }
            }

            was_active = true;

            // Cap backlog at ~50 ms (2400 samples) so latency never drifts after system sleep/wake
            let avail = in_rx.occupied_len();
            if avail > DF_HOP * 5 {
                let to_drop = avail - DF_HOP * 2;
                for _ in 0..to_drop {
                    if in_rx.try_pop().is_none() {
                        break;
                    }
                }
                frame_pos = 0;
            }

            while frame_pos < DF_HOP {
                match in_rx.try_pop() {
                    Some(s) => {
                        noisy[[0, frame_pos]] = if s.is_finite() { s } else { 0.0 };
                        frame_pos += 1;
                    }
                    None => break,
                }
            }

            if frame_pos < DF_HOP {
                thread::sleep(Duration::from_millis(1));
                continue;
            }

            if let Some(m) = model.as_mut() {
                let strength = f32::from_bits(strength_bits.load(Ordering::Relaxed));
                let (atten_db, pf_beta) = df_params_from_strength(strength);
                if (atten_db - last_atten_db).abs() > 0.25 {
                    m.set_atten_lim(atten_db);
                    last_atten_db = atten_db;
                }
                if (pf_beta - last_pf_beta).abs() > 0.002 {
                    m.set_pf_beta(pf_beta);
                    last_pf_beta = pf_beta;
                }
                // Slightly tighten DeepFilterNet3's internal low-SNR speech threshold at high
                // suppression (85%..100%) to reject weak background video/music chatter cleanly.
                m.min_db_thresh = if strength >= 0.95 {
                    -6.0
                } else if strength >= 0.80 {
                    -8.0
                } else {
                    -10.0
                };

                if m.process(noisy.view(), enhanced.view_mut()).is_ok() {
                    // Push all 480 denoised samples to RT ring (never block shutdown)
                    let mut pushed = 0usize;
                    while pushed < DF_HOP && !shutdown.load(Ordering::Acquire) {
                        let raw = enhanced[[0, pushed]];
                        let clean = if raw.is_finite() {
                            raw.clamp(-2.0, 2.0)
                        } else {
                            0.0
                        };
                        if out_tx.try_push(clean).is_ok() {
                            pushed += 1;
                        } else {
                            // Output ring full (RT not consuming right now); drop remainder cleanly
                            break;
                        }
                    }
                }
            }
            frame_pos = 0;
        }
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
        self.rn_pos = 0;
        self.df_primed = false;
        self.df_mix = 0.0;
        self.df_last_out = 0.0;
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
        let was_df = self.config.enabled && self.config.engine == DenoiseEngine::DeepFilterNet;
        let is_df = config.enabled && config.engine == DenoiseEngine::DeepFilterNet;
        self.config = config;
        self.df_strength_bits
            .store(config.strength.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.df_active.store(is_df, Ordering::Release);
        if was_df && !is_df {
            self.df_primed = false;
            self.df_mix = 0.0;
            self.df_last_out = 0.0;
        }
    }

    #[inline]
    fn step_rnnoise_48k(&mut self, mono_48k: f32) -> f32 {
        self.rn_in_buf[self.rn_pos] = mono_48k * 32767.0;
        let dry_delayed = self.rn_dry_buf[self.rn_pos];
        self.rn_dry_buf[self.rn_pos] = mono_48k;
        let wet = self.rn_out_buf[self.rn_pos] * (1.0 / 32767.0);
        self.rn_pos += 1;

        if self.rn_pos >= FRAME_SIZE {
            self.rnnoise_state
                .process_frame(&mut self.rn_out_buf, &self.rn_in_buf);
            self.rn_pos = 0;
        }

        let strength = self.config.strength.clamp(0.0, 1.0);
        dry_delayed * (1.0 - strength) + wet * strength
    }

    #[inline]
    fn step_48k(&mut self, mono_48k: f32) -> f32 {
        if self.config.engine == DenoiseEngine::DeepFilterNet {
            let _ = self.df_in_tx.try_push(mono_48k);

            if self.df_ready.load(Ordering::Acquire) {
                if !self.df_primed && self.df_out_rx.occupied_len() >= DF_HOP {
                    self.df_primed = true;
                }
                if self.df_primed {
                    // Keep latency bounded if output ring ever accumulated extra frames
                    while self.df_out_rx.occupied_len() > DF_HOP * 4 {
                        if self.df_out_rx.try_pop().is_none() {
                            break;
                        }
                    }
                    let df_sample = match self.df_out_rx.try_pop() {
                        Some(s) => {
                            self.df_last_out = s;
                            s
                        }
                        None => {
                            // Smooth hold/decay on rare single-frame underrun (zero click)
                            self.df_last_out *= 0.985;
                            self.df_last_out
                        }
                    };
                    if self.df_mix < 1.0 {
                        let fallback = self.step_rnnoise_48k(mono_48k);
                        self.df_mix = (self.df_mix + (1.0 / DF_CROSSFADE_SAMPLES)).min(1.0);
                        return fallback * (1.0 - self.df_mix) + df_sample * self.df_mix;
                    }
                    return df_sample;
                }
            }

            // While DeepFilterNet3 initializes (~200 ms) or primes its first 10 ms frame,
            // seamlessly run RNNoise so mic audio is already clean with zero dropouts.
            return self.step_rnnoise_48k(mono_48k);
        }

        // Drain any leftover DeepFilterNet output when switched back to RNNoise
        for _ in 0..8 {
            if self.df_out_rx.try_pop().is_none() {
                break;
            }
        }
        self.step_rnnoise_48k(mono_48k)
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

    /// Process a stereo sample pair (Mic is treated as mono sum for AI denoising).
    /// Strictly ZERO heap allocations and ZERO blocking locks on the real-time audio thread.
    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.config.enabled {
            return (l, r);
        }

        let mono = 0.5 * (l + r);
        if (self.sample_rate - AI_RATE).abs() < 1.0 {
            let out = self.step_48k(mono);
            return (out, out);
        }

        // Anti-alias filter before downsampling when primary rate > 48 kHz
        let filt_in = if self.sample_rate > AI_RATE {
            self.aa_in += self.aa_coeff * (mono - self.aa_in);
            self.aa_in
        } else {
            mono
        };

        // Advance phase in 48 kHz output ticks per host sample
        let ratio = AI_RATE / self.sample_rate;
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

        if self.sample_rate > AI_RATE {
            self.aa_out += self.aa_coeff * (out - self.aa_out);
            out = self.aa_out;
        }
        (out, out)
    }
}

impl Drop for MicDenoiser {
    fn drop(&mut self) {
        self.df_shutdown.store(true, Ordering::Release);
        self.df_active.store(false, Ordering::Release);
        if let Some(handle) = self.df_worker.take() {
            let _ = handle.join();
        }
    }
}

impl Default for MicDenoiser {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deepfilternet3_loads_and_attenuates_broadband_noise() {
        let mut denoiser = MicDenoiser::with_sample_rate(48_000.0);
        denoiser.set_config(DenoiseConfig {
            enabled: true,
            strength: 1.0,
            engine: DenoiseEngine::DeepFilterNet,
        });

        // Wait up to 5s for lazy DeepFilterNet3 ONNX initialization on worker thread
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !denoiser.df_ready.load(Ordering::Acquire) {
            assert!(
                std::time::Instant::now() < deadline,
                "DeepFilterNet3 worker failed to initialize in time"
            );
            thread::sleep(Duration::from_millis(10));
        }

        // Feed 600 ms of synthetic broadband stationary noise in 10 ms bursts so DFNet3's
        // feature normalization & post-filter settle onto the noise floor, then measure the tail.
        let mut lcg: u64 = 0x1234_5678_9abc_def0;
        let mut input_sq = 0.0_f64;
        let mut output_sq = 0.0_f64;
        let mut measured = 0usize;

        for block in 0..45 {
            for _ in 0..DF_HOP {
                lcg = lcg.wrapping_mul(6364136223846793005).wrapping_add(1);
                let n = (((lcg >> 32) as f32) / (u32::MAX as f32) - 0.5) * 0.25;
                let (ol, or) = denoiser.process_sample(n, n);
                assert!(ol.is_finite() && or.is_finite(), "Non-finite output from DFNet3");
                if block >= 25 {
                    input_sq += (n as f64) * (n as f64);
                    output_sq += (ol as f64) * (ol as f64);
                    measured += 1;
                }
            }
            thread::sleep(Duration::from_millis(8));
        }

        let in_rms = (input_sq / measured as f64).sqrt();
        let out_rms = (output_sq / measured as f64).sqrt();
        assert!(
            denoiser.df_primed,
            "DeepFilterNet3 worker should have primed output ring"
        );
        assert!(
            out_rms < in_rms * 0.25,
            "Expected DeepFilterNet3 to strongly suppress broadband noise: in_rms={in_rms:.4}, out_rms={out_rms:.4}"
        );
    }
}
