use std::f32::consts::{PI, TAU};

pub const FFT_SIZE: usize = 1024;
pub const SPECTRUM_BINS: usize = 64;
pub const SPECTRUM_FLOOR_DB: f32 = -72.0;

/// Real-time-decoupled 1024-point Hann-windowed FFT spectrum analyzer.
/// Produces 64 log-spaced frequency bins spanning 20 Hz .. 20 kHz in dBFS (`-72..0`),
/// aligned 1:1 with the logarithmic frequency axis of the 10-band EQ canvas.
///
/// Runs strictly on a non-real-time analysis worker thread (never on the RT audio thread).
pub struct SpectrumAnalyzer {
    sample_rate: f32,
    ring: [f32; FFT_SIZE],
    write_pos: usize,
    samples_since_fft: usize,
    window: [f32; FFT_SIZE],
    re: [f32; FFT_SIZE],
    im: [f32; FFT_SIZE],
    bins_db: [f32; SPECTRUM_BINS],
    smoothed_db: [f32; SPECTRUM_BINS],
    bin_ranges: [(usize, usize); SPECTRUM_BINS],
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let mut window = [0.0_f32; FFT_SIZE];
        for (i, w) in window.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (TAU * i as f32 / (FFT_SIZE as f32)).cos());
        }

        let mut analyzer = Self {
            sample_rate: sr,
            ring: [0.0; FFT_SIZE],
            write_pos: 0,
            samples_since_fft: 0,
            window,
            re: [0.0; FFT_SIZE],
            im: [0.0; FFT_SIZE],
            bins_db: [SPECTRUM_FLOOR_DB; SPECTRUM_BINS],
            smoothed_db: [SPECTRUM_FLOOR_DB; SPECTRUM_BINS],
            bin_ranges: [(1, 1); SPECTRUM_BINS],
        };
        analyzer.rebuild_bin_ranges();
        analyzer
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8_000.0);
        if (sr - self.sample_rate).abs() > 1.0 {
            self.sample_rate = sr;
            self.rebuild_bin_ranges();
        }
    }

    fn rebuild_bin_ranges(&mut self) {
        let nyquist_bin = FFT_SIZE / 2;
        let min_f = 20.0_f32;
        let max_f = 20_000.0_f32;
        let log_min = min_f.ln();
        let log_span = (max_f / min_f).ln();
        let hz_per_bin = self.sample_rate / FFT_SIZE as f32;

        for i in 0..SPECTRUM_BINS {
            let t0 = i as f32 / SPECTRUM_BINS as f32;
            let t1 = (i + 1) as f32 / SPECTRUM_BINS as f32;
            let f0 = (log_min + t0 * log_span).exp();
            let f1 = (log_min + t1 * log_span).exp();
            let b0 = ((f0 / hz_per_bin).floor() as usize).clamp(1, nyquist_bin - 1);
            let b1 = ((f1 / hz_per_bin).ceil() as usize).clamp(b0 + 1, nyquist_bin);
            self.bin_ranges[i] = (b0, b1);
        }
    }

    /// Push mono samples; recomputes FFT whenever at least half a window (512 samples) has arrived.
    pub fn push_samples(&mut self, samples: &[f32]) {
        for &s in samples {
            let clean = if s.is_finite() { s } else { 0.0 };
            self.ring[self.write_pos] = clean;
            self.write_pos = (self.write_pos + 1) % FFT_SIZE;
            self.samples_since_fft += 1;
            if self.samples_since_fft >= FFT_SIZE / 2 {
                self.samples_since_fft = 0;
                self.compute_fft();
            }
        }
    }

    /// Smoothly decay displayed bins toward floor when no audio is arriving.
    pub fn decay_step(&mut self) {
        for i in 0..SPECTRUM_BINS {
            self.smoothed_db[i] =
                (self.smoothed_db[i] - 2.4).max(SPECTRUM_FLOOR_DB);
        }
    }

    pub fn bins(&self) -> [f32; SPECTRUM_BINS] {
        self.smoothed_db
    }

    pub fn peak_bin_db(&self) -> f32 {
        self.smoothed_db
            .iter()
            .copied()
            .fold(SPECTRUM_FLOOR_DB, f32::max)
    }

    fn compute_fft(&mut self) {
        // Copy ring buffer in chronological order with Hann window applied
        for i in 0..FFT_SIZE {
            let idx = (self.write_pos + i) % FFT_SIZE;
            self.re[i] = self.ring[idx] * self.window[i];
            self.im[i] = 0.0;
        }

        fft_radix2_inplace(&mut self.re, &mut self.im);

        // Coherent gain of Hann window is 0.5 -> scale single-sided magnitude by 4 / N
        let norm = 4.0 / (FFT_SIZE as f32);
        for (out_idx, &(b0, b1)) in self.bin_ranges.iter().enumerate() {
            let mut max_mag_sq = 0.0_f32;
            for k in b0..b1 {
                let m2 = self.re[k] * self.re[k] + self.im[k] * self.im[k];
                if m2 > max_mag_sq {
                    max_mag_sq = m2;
                }
            }
            let mag = max_mag_sq.sqrt() * norm;
            let db = if mag <= 1e-6 {
                SPECTRUM_FLOOR_DB
            } else {
                (20.0 * mag.log10()).clamp(SPECTRUM_FLOOR_DB, 0.0)
            };
            self.bins_db[out_idx] = db;

            // Fast attack, smooth visual release
            let prev = self.smoothed_db[out_idx];
            self.smoothed_db[out_idx] = if db >= prev {
                prev + (db - prev) * 0.62
            } else {
                prev + (db - prev) * 0.22
            };
        }
    }
}

/// Iterative in-place radix-2 Cooley-Tukey FFT (power-of-two length).
fn fft_radix2_inplace(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);

    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    // Butterfly stages
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = -TAU / (len as f32);
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();

        let mut start = 0usize;
        while start < n {
            let mut w_re = 1.0_f32;
            let mut w_im = 0.0_f32;
            for k in 0..half {
                let u_idx = start + k;
                let v_idx = u_idx + half;
                let vr = re[v_idx] * w_re - im[v_idx] * w_im;
                let vi = re[v_idx] * w_im + im[v_idx] * w_re;
                let ur = re[u_idx];
                let ui = im[u_idx];
                re[u_idx] = ur + vr;
                im[u_idx] = ui + vi;
                re[v_idx] = ur - vr;
                im[v_idx] = ui - vi;

                let next_w_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_w_re;
            }
            start += len;
        }
        len <<= 1;
    }
}

#[derive(Debug, Clone, Copy)]
struct KWeightBiquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl KWeightBiquad {
    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

fn build_k_weight_stages(sample_rate: f64) -> (KWeightBiquad, KWeightBiquad) {
    let fs = sample_rate.max(8_000.0);

    // Stage 1: ITU-R BS.1770-4 pre-filter high-shelf (+4 dB @ 1681.97 Hz)
    let f0_1 = 1681.974450955533_f64;
    let g_db = 3.999843853973347_f64;
    let q_1 = 0.7071752369554196_f64;
    let k1 = (PI as f64 * f0_1 / fs).tan();
    let vh = 10.0_f64.powf(g_db / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0_1 = 1.0 + k1 / q_1 + k1 * k1;
    let stage1 = KWeightBiquad {
        b0: (vh + vb * k1 / q_1 + k1 * k1) / a0_1,
        b1: 2.0 * (k1 * k1 - vh) / a0_1,
        b2: (vh - vb * k1 / q_1 + k1 * k1) / a0_1,
        a1: 2.0 * (k1 * k1 - 1.0) / a0_1,
        a2: (1.0 - k1 / q_1 + k1 * k1) / a0_1,
        z1: 0.0,
        z2: 0.0,
    };

    // Stage 2: ITU-R BS.1770-4 RLB high-pass (38.14 Hz)
    let f0_2 = 38.13547087602444_f64;
    let q_2 = 0.5003270373238773_f64;
    let k2 = (PI as f64 * f0_2 / fs).tan();
    let a0_2 = 1.0 + k2 / q_2 + k2 * k2;
    let stage2 = KWeightBiquad {
        b0: 1.0 / a0_2,
        b1: -2.0 / a0_2,
        b2: 1.0 / a0_2,
        a1: 2.0 * (k2 * k2 - 1.0) / a0_2,
        a2: (1.0 - k2 / q_2 + k2 * k2) / a0_2,
        z1: 0.0,
        z2: 0.0,
    };

    (stage1, stage2)
}

const LUFS_BLOCKS_3S: usize = 30; // 30 x 100 ms = 3.0 s Short-Term LUFS window

/// ITU-R BS.1770-4 K-weighted Short-Term (3.0 s) stereo LUFS loudness meter.
/// Runs strictly on a non-real-time worker thread.
pub struct LufsMeter {
    sample_rate: f64,
    l_s1: KWeightBiquad,
    l_s2: KWeightBiquad,
    r_s1: KWeightBiquad,
    r_s2: KWeightBiquad,
    block_len: usize,
    cur_frames: usize,
    cur_sum_sq: f64,
    blocks: [f64; LUFS_BLOCKS_3S],
    block_pos: usize,
    filled_blocks: usize,
}

impl LufsMeter {
    pub fn new(sample_rate: f32) -> Self {
        let sr = (sample_rate as f64).max(8_000.0);
        let (s1, s2) = build_k_weight_stages(sr);
        Self {
            sample_rate: sr,
            l_s1: s1,
            l_s2: s2,
            r_s1: s1,
            r_s2: s2,
            block_len: ((sr * 0.1).round() as usize).max(64),
            cur_frames: 0,
            cur_sum_sq: 0.0,
            blocks: [0.0; LUFS_BLOCKS_3S],
            block_pos: 0,
            filled_blocks: 0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let sr = (sample_rate as f64).max(8_000.0);
        if (sr - self.sample_rate).abs() > 1.0 {
            let (s1, s2) = build_k_weight_stages(sr);
            self.sample_rate = sr;
            self.l_s1 = s1;
            self.l_s2 = s2;
            self.r_s1 = s1;
            self.r_s2 = s2;
            self.block_len = ((sr * 0.1).round() as usize).max(64);
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.l_s1.reset();
        self.l_s2.reset();
        self.r_s1.reset();
        self.r_s2.reset();
        self.cur_frames = 0;
        self.cur_sum_sq = 0.0;
        self.blocks.fill(0.0);
        self.block_pos = 0;
        self.filled_blocks = 0;
    }

    #[inline]
    pub fn push_stereo(&mut self, l: f32, r: f32) {
        let lf = if l.is_finite() { l as f64 } else { 0.0 };
        let rf = if r.is_finite() { r as f64 } else { 0.0 };
        let kl = self.l_s2.process(self.l_s1.process(lf));
        let kr = self.r_s2.process(self.r_s1.process(rf));
        self.cur_sum_sq += kl * kl + kr * kr;
        self.cur_frames += 1;

        if self.cur_frames >= self.block_len {
            let mean_sq = self.cur_sum_sq / (self.cur_frames as f64);
            self.blocks[self.block_pos] = mean_sq;
            self.block_pos = (self.block_pos + 1) % LUFS_BLOCKS_3S;
            if self.filled_blocks < LUFS_BLOCKS_3S {
                self.filled_blocks += 1;
            }
            self.cur_frames = 0;
            self.cur_sum_sq = 0.0;
        }
    }

    /// Push one silent 100 ms block so LUFS decays naturally when a stream goes idle.
    pub fn push_silence_block(&mut self) {
        self.blocks[self.block_pos] = 0.0;
        self.block_pos = (self.block_pos + 1) % LUFS_BLOCKS_3S;
        if self.filled_blocks < LUFS_BLOCKS_3S {
            self.filled_blocks += 1;
        }
    }

    /// ITU-R BS.1770-4 Short-Term Loudness (3.0 s sliding window) in LUFS (`-96.0` when silent).
    pub fn short_term_lufs(&self) -> f32 {
        if self.filled_blocks == 0 {
            if self.cur_frames == 0 {
                return -96.0;
            }
            let partial = self.cur_sum_sq / (self.cur_frames as f64);
            if partial <= 1e-10 {
                return -96.0;
            }
            return (-0.691 + 10.0 * partial.log10()).clamp(-70.0, 3.0) as f32;
        }

        let sum: f64 = self.blocks[..self.filled_blocks].iter().sum();
        let avg = sum / (self.filled_blocks as f64);
        if avg <= 1e-10 {
            -96.0
        } else {
            (-0.691 + 10.0 * avg.log10()).clamp(-70.0, 3.0) as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fft_440hz_sine_peaks_at_440hz() {
        let sr = 48_000.0_f32;
        let mut analyzer = SpectrumAnalyzer::new(sr);
        let samples: Vec<f32> = (0..4096)
            .map(|i| (TAU * 440.0 * (i as f32) / sr).sin() * 0.5)
            .collect();
        analyzer.push_samples(&samples);

        let bins = analyzer.bins();
        let (peak_idx, peak_val) = bins
            .iter()
            .enumerate()
            .fold((0usize, -100.0_f32), |(bi, bv), (i, &v)| {
                assert!(v.is_finite(), "FFT bin {} produced NaN/Inf", i);
                if v > bv { (i, v) } else { (bi, bv) }
            });

        // Expected log-axis index for 440 Hz across 20..20000 Hz (64 bins)
        let norm_440 = (440.0_f32 / 20.0).ln() / (20_000.0_f32 / 20.0).ln();
        let expected_idx = (norm_440 * SPECTRUM_BINS as f32).floor() as usize;

        assert!(
            peak_idx.abs_diff(expected_idx) <= 1,
            "Expected 440 Hz peak near bin {}, got bin {} ({:.1} dB)",
            expected_idx,
            peak_idx,
            peak_val
        );
        assert!(peak_val > -14.0, "Expected strong 440 Hz tone peak, got {:.1} dB", peak_val);
        assert!(
            bins[SPECTRUM_BINS - 2] < -50.0,
            "Expected quiet high-frequency floor, got {:.1} dB",
            bins[SPECTRUM_BINS - 2]
        );
    }

    #[test]
    fn test_lufs_1khz_sine_calibration() {
        let sr = 48_000.0_f32;
        let mut lufs = LufsMeter::new(sr);
        // Stereo 1 kHz sine at -14 dBFS peak -> BS.1770-4 stereo sum reads right near -14.0 LUFS
        let amp = 10.0_f32.powf(-14.0 / 20.0);
        for i in 0..(48_000 * 3 + 4800) {
            let s = (TAU * 1000.0 * (i as f32) / sr).sin() * amp;
            lufs.push_stereo(s, s);
        }
        let reading = lufs.short_term_lufs();
        assert!(
            (reading - (-14.0)).abs() < 0.4,
            "Expected BS.1770-4 1 kHz stereo -14 dBFS sine near -14.0 LUFS, got {:.2} LUFS",
            reading
        );
    }
}
