use ringbuf::{
    traits::{Consumer, Observer, Producer, Split},
    HeapCons, HeapProd, HeapRb,
};

/// Stereo interleaved adaptive resampler bridging an input audio stream (USB/IP virtual speaker,
/// 44.1 kHz USB mic, or virtual audio cable) into the mixer engine's hardware clock.
///
/// Key fidelity properties (strictly zero-allocation & RT-safe):
/// - **Bit-exact 1:1 pass-through** when input & output rates match and smoothed buffer fill
///   is within the deadband (`±240` frames), eliminating unnecessary interpolation & FM flutter.
/// - **4-point Catmull-Rom cubic Hermite interpolation** whenever fractional resampling or
///   long-term crystal clock drift correction (`±0.05%` max, ~1.7s EMA smoothing) is active.
pub struct AdaptiveInputProducer {
    prod: HeapProd<f32>,
}

impl AdaptiveInputProducer {
    /// Push interleaved stereo float frames from the input producer (RT-safe, zero alloc).
    #[inline]
    pub fn push_interleaved(&mut self, samples: &[f32], channels: usize) {
        if channels == 0 {
            return;
        }
        if channels == 1 {
            for &s in samples {
                let _ = self.prod.try_push(s);
                let _ = self.prod.try_push(s);
            }
        } else {
            for frame in samples.chunks_exact(channels) {
                let _ = self.prod.try_push(frame[0]);
                let _ = self.prod.try_push(frame[1]);
            }
        }
    }
}

#[inline]
fn catmull_rom(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * y1)
        + (-y0 + y2) * t
        + (2.0 * y0 - 5.0 * y1 + 4.0 * y2 - y3) * t2
        + (-y0 + 3.0 * y1 - 3.0 * y2 + y3) * t3)
}

pub struct AdaptiveInputConsumer {
    cons: HeapCons<f32>,
    nominal_ratio: f64,
    same_rate: bool,
    phase: f64,
    // 4-point history window (y0, y1, y2, y3) for Catmull-Rom cubic interpolation
    h_l: [f32; 4],
    h_r: [f32; 4],
    primed: bool,
    target_fill_frames: usize,
    prime_threshold_frames: usize,
    smoothed_fill: f64,
}

impl AdaptiveInputConsumer {
    /// Create a matched lock-free producer/consumer pair with pre-allocated capacity.
    pub fn pair(
        input_rate: u32,
        output_rate: u32,
        capacity_frames: usize,
    ) -> (AdaptiveInputProducer, Self) {
        let cap_frames = capacity_frames.max(2048);
        let rb = HeapRb::<f32>::new(cap_frames * 2);
        let (prod, cons) = rb.split();
        let in_r = input_rate.max(8000);
        let out_r = output_rate.max(8000);
        let nominal_ratio = (in_r as f64) / (out_r as f64);
        // 30 ms (1440 frames at 48 kHz) target fill for 8192-frame native virtual buffers absorbs
        // heavy Windows app/game launch spikes cleanly while keeping low latency.
        let target_fill = if cap_frames >= 8192 {
            1440
        } else {
            (cap_frames / 8).clamp(512, 1024)
        };
        let prime_thresh = target_fill;

        (
            AdaptiveInputProducer { prod },
            Self {
                cons,
                nominal_ratio,
                same_rate: in_r == out_r,
                phase: 0.0,
                h_l: [0.0; 4],
                h_r: [0.0; 4],
                primed: false,
                target_fill_frames: target_fill,
                prime_threshold_frames: prime_thresh,
                smoothed_fill: target_fill as f64,
            },
        )
    }

    #[inline]
    fn advance_sample(&mut self) -> bool {
        self.h_l[0] = self.h_l[1];
        self.h_l[1] = self.h_l[2];
        self.h_l[2] = self.h_l[3];
        self.h_r[0] = self.h_r[1];
        self.h_r[1] = self.h_r[2];
        self.h_r[2] = self.h_r[3];

        if let (Some(l), Some(r)) = (self.cons.try_pop(), self.cons.try_pop()) {
            self.h_l[3] = l;
            self.h_r[3] = r;
            true
        } else {
            // Underrun: smoothly decay toward zero instead of hard-clicking
            self.h_l[3] = self.h_l[2] * 0.94;
            self.h_r[3] = self.h_r[2] * 0.94;
            false
        }
    }

    /// Pull `frames` stereo samples resampled to the mixer's clock (RT-safe, zero alloc).
    #[inline]
    pub fn pull_stereo(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let frames = out_l.len().min(out_r.len());
        let avail_frames = self.cons.occupied_len() / 2;

        if !self.primed {
            if avail_frames < self.prime_threshold_frames {
                out_l[..frames].fill(0.0);
                out_r[..frames].fill(0.0);
                return;
            }
            if let (Some(l0), Some(r0)) = (self.cons.try_pop(), self.cons.try_pop()) {
                let (l1, r1) = match (self.cons.try_pop(), self.cons.try_pop()) {
                    (Some(l), Some(r)) => (l, r),
                    _ => (l0, r0),
                };
                let (l2, r2) = match (self.cons.try_pop(), self.cons.try_pop()) {
                    (Some(l), Some(r)) => (l, r),
                    _ => (l1, r1),
                };
                self.h_l = [l0, l0, l1, l2];
                self.h_r = [r0, r0, r1, r2];
                self.phase = 0.0;
                self.smoothed_fill = avail_frames as f64;
                self.primed = true;
            }
        }

        // Slow EMA (~1.7 s time constant at 10 ms callbacks) ignores normal 10 ms USB/WASAPI
        // packet burst oscillation completely — eliminating 100 Hz FM pitch modulation!
        self.smoothed_fill += 0.006 * ((avail_frames as f64) - self.smoothed_fill);
        let fill_error = self.smoothed_fill - (self.target_fill_frames as f64);

        // Deadband (±512 frames = ±10.7 ms at 48 kHz, slightly wider than one 10 ms USB/WASAPI burst)
        // keeps matched 48 kHz clocks at exact 1.0 ratio with zero resampling distortion.
        let deadband = 512.0;
        let drift_adjust = if fill_error.abs() <= deadband {
            0.0
        } else {
            let excess = fill_error - fill_error.signum() * deadband;
            // Ultra-gentle slew (±0.05% max, ~0.8 cents — completely inaudible)
            (excess * 0.000_000_45).clamp(-0.0005, 0.0005)
        };
        let step = (self.nominal_ratio * (1.0 + drift_adjust)).clamp(0.25, 4.0);

        // Fast bit-exact 1:1 path when rates match, inside deadband, and phase is aligned
        if self.same_rate && drift_adjust == 0.0 && self.phase.abs() < 1e-6 {
            self.phase = 0.0;
            for i in 0..frames {
                out_l[i] = self.h_l[1];
                out_r[i] = self.h_r[1];
                self.advance_sample();
            }
            return;
        }

        // High-precision 4-point Catmull-Rom cubic Hermite resampling path
        for i in 0..frames {
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.advance_sample();
            }

            let t = self.phase as f32;
            out_l[i] = catmull_rom(self.h_l[0], self.h_l[1], self.h_l[2], self.h_l[3], t);
            out_r[i] = catmull_rom(self.h_r[0], self.h_r[1], self.h_r[2], self.h_r[3], t);
            self.phase += step;
        }

        // Gently snap tiny residual phase (< 1e-4) back to 0 when drift settles to zero
        if self.same_rate && drift_adjust == 0.0 && self.phase < 1e-4 {
            self.phase = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn test_asrc_bit_exact_passthrough_under_10ms_bursts() {
        let (mut prod, mut cons) = AdaptiveInputConsumer::pair(48_000, 48_000, 8192);
        // Simulate 10 ms USB/IP bursts (480 stereo frames each) + 10 ms WASAPI pulls
        let mut pushed_l = Vec::new();
        let mut pulled_l = Vec::new();
        let mut burst = vec![0.0_f32; 480 * 2];
        let mut out_l = vec![0.0_f32; 480];
        let mut out_r = vec![0.0_f32; 480];

        let mut sample_idx = 0usize;
        // Pre-fill 3 bursts (30 ms = 1440 frames >= 1024 prime threshold)
        for _ in 0..3 {
            for f in 0..480 {
                let s = ((sample_idx as f32) * TAU * 997.0 / 48_000.0).sin() * 0.7;
                burst[f * 2] = s;
                burst[f * 2 + 1] = -s;
                pushed_l.push(s);
                sample_idx += 1;
            }
            prod.push_interleaved(&burst, 2);
        }

        // Run 40 cycles (400 ms) of interleaved 10 ms burst pushes and 10 ms pulls
        for _ in 0..40 {
            cons.pull_stereo(&mut out_l, &mut out_r);
            pulled_l.extend_from_slice(&out_l);

            for f in 0..480 {
                let s = ((sample_idx as f32) * TAU * 997.0 / 48_000.0).sin() * 0.7;
                burst[f * 2] = s;
                burst[f * 2 + 1] = -s;
                pushed_l.push(s);
                sample_idx += 1;
            }
            prod.push_interleaved(&burst, 2);
        }

        // Compare output samples against input: must match bit-for-bit (< 1e-6 error)
        let max_err = pulled_l
            .iter()
            .zip(pushed_l.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_err < 1e-6,
            "expected bit-exact 1:1 pass-through at matched 48 kHz, got max_err={max_err}"
        );
    }

    #[test]
    fn test_asrc_cubic_resampling_44k1_to_48k_low_distortion() {
        let (mut prod, mut cons) = AdaptiveInputConsumer::pair(44_100, 48_000, 8192);
        let freq = 1000.0_f32;
        let total_in = 4410; // 100 ms at 44.1 kHz
        let mut inter = Vec::with_capacity(total_in * 2);
        for i in 0..total_in {
            let s = (TAU * freq * (i as f32) / 44_100.0).sin() * 0.5;
            inter.push(s);
            inter.push(s);
        }
        prod.push_interleaved(&inter, 2);

        let mut out_l = vec![0.0_f32; 2048];
        let mut out_r = vec![0.0_f32; 2048];
        cons.pull_stereo(&mut out_l, &mut out_r);

        // Measure SNR of resampled 1 kHz sine at 48 kHz (skip first 32 transient samples)
        let slice = &out_l[32..1920];
        let n = slice.len() as f64;
        let mut re = 0.0_f64;
        let mut im = 0.0_f64;
        let mut total_pow = 0.0_f64;
        for (k, &v) in slice.iter().enumerate() {
            let vf = v as f64;
            total_pow += vf * vf;
            let ang = 2.0 * std::f64::consts::PI * 1000.0 * (k as f64) / 48_000.0;
            re += vf * ang.cos();
            im += vf * ang.sin();
        }
        let fund_pow = 2.0 * (re * re + im * im) / (n * n);
        let avg_pow = total_pow / n;
        let noise_pow = (avg_pow - fund_pow).max(1e-12);
        let snr_db = 10.0 * (fund_pow / noise_pow).log10();
        assert!(
            snr_db > 55.0,
            "expected high-fidelity cubic ASRC SNR > 55 dB at 1 kHz, got {snr_db:.1} dB"
        );
    }
}
