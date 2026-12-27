use std::f32::consts::PI;

use crate::dsp::smoother::{db_to_linear, OnePoleSmoother};
use crate::protocol::{BiquadCoeffs, ChannelEnhancerConfig};

#[inline]
fn process_biquad(x: f32, c: &BiquadCoeffs, z1: &mut f32, z2: &mut f32) -> f32 {
    let y = c.b0 * x + *z1;
    *z1 = c.b1 * x - c.a1 * y + *z2;
    *z2 = c.b2 * x - c.a2 * y;
    y
}

fn compute_bandpass(freq_hz: f32, q: f32, sample_rate: f32) -> BiquadCoeffs {
    let sr = sample_rate.max(8_000.0);
    let w0 = 2.0 * PI * freq_hz.clamp(20.0, sr * 0.45) / sr;
    let cos_w0 = w0.cos();
    let alpha = w0.sin() / (2.0 * q.max(0.25));
    let a0 = 1.0 + alpha;
    BiquadCoeffs {
        b0: alpha / a0,
        b1: 0.0,
        b2: -alpha / a0,
        a1: (-2.0 * cos_w0) / a0,
        a2: (1.0 - alpha) / a0,
    }
}

fn compute_low_shelf(freq_hz: f32, gain_db: f32, q: f32, sample_rate: f32) -> BiquadCoeffs {
    if gain_db.abs() < 0.05 {
        return BiquadCoeffs::BYPASS;
    }
    let sr = sample_rate.max(8_000.0);
    let a = 10.0_f32.powf(gain_db / 40.0);
    let w0 = 2.0 * PI * freq_hz.clamp(20.0, sr * 0.45) / sr;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();
    let alpha = sin_w0 / (2.0 * q.max(0.25));
    let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

    let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
    let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
    let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
    let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
    let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
    let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

    BiquadCoeffs {
        b0: b0 / a0,
        b1: b1 / a0,
        b2: b2 / a0,
        a1: a1 / a0,
        a2: a2 / a0,
    }
}

/// Real-time per-channel enhancement DSP:
/// 1. Split-band **De-Esser** (6.5 kHz sidechain detector attenuates harsh sibilance while preserving voice body)
/// 2. **Bass Enhancer** (85 Hz smooth low-shelf boost with subtle saturation)
/// 3. **Stereo Width** (Mid/Side spatial control: 0.0 = mono, 1.0 = natural, 2.0 = wide)
///
/// Strictly zero heap allocations and zero locks in `process_sample`.
pub struct ChannelEnhancer {
    sample_rate: f32,
    config: ChannelEnhancerConfig,
    // De-esser split-band filter (6.5 kHz bandpass for sibilance extraction)
    deess_bp: BiquadCoeffs,
    deess_z1_l: f32,
    deess_z2_l: f32,
    deess_z1_r: f32,
    deess_z2_r: f32,
    deess_env: f32,
    deess_atk: f32,
    deess_rel: f32,
    // Bass boost shelf (85 Hz)
    bass_shelf: BiquadCoeffs,
    bass_z1_l: f32,
    bass_z2_l: f32,
    bass_z1_r: f32,
    bass_z2_r: f32,
    bass_mix: OnePoleSmoother,
    // Stereo width smoother
    width_smoother: OnePoleSmoother,
}

impl ChannelEnhancer {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let mut s = Self {
            sample_rate: sr,
            config: ChannelEnhancerConfig::default(),
            deess_bp: compute_bandpass(6_500.0, 1.5, sr),
            deess_z1_l: 0.0,
            deess_z2_l: 0.0,
            deess_z1_r: 0.0,
            deess_z2_r: 0.0,
            deess_env: 0.0,
            deess_atk: (-1.0 / (0.0015 * sr)).exp(),
            deess_rel: (-1.0 / (0.045 * sr)).exp(),
            bass_shelf: BiquadCoeffs::BYPASS,
            bass_z1_l: 0.0,
            bass_z2_l: 0.0,
            bass_z1_r: 0.0,
            bass_z2_r: 0.0,
            bass_mix: OnePoleSmoother::new(0.0, 10.0, sr),
            width_smoother: OnePoleSmoother::new(1.0, 10.0, sr),
        };
        s.set_config(ChannelEnhancerConfig::default());
        s
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8_000.0);
        self.sample_rate = sr;
        self.deess_bp = compute_bandpass(6_500.0, 1.5, sr);
        self.deess_atk = (-1.0 / (0.0015 * sr)).exp();
        self.deess_rel = (-1.0 / (0.045 * sr)).exp();
        self.bass_mix.set_time_ms(10.0, sr);
        self.width_smoother.set_time_ms(10.0, sr);
        self.recompute_bass();
    }

    pub fn set_config(&mut self, mut config: ChannelEnhancerConfig) {
        config.deesser_amount = config.deesser_amount.clamp(0.0, 1.0);
        config.bass_boost_db = config.bass_boost_db.clamp(0.0, 12.0);
        config.stereo_width = config.stereo_width.clamp(0.0, 2.0);
        self.config = config;
        self.recompute_bass();
        self.bass_mix
            .set_target(if config.bass_boost_db > 0.05 { 1.0 } else { 0.0 });
        self.width_smoother.set_target(config.stereo_width);
    }

    fn recompute_bass(&mut self) {
        let db = self.config.bass_boost_db.clamp(0.0, 12.0);
        if db > 0.05 {
            self.bass_shelf = compute_low_shelf(85.0, db, 0.72, self.sample_rate);
        }
        // When bass_boost_db drops to 0, keep the last low-shelf coefficients intact while
        // `bass_mix` smoothly crossfades 1.0 -> 0.0 over 10 ms to avoid an abrupt bypass click.
    }

    #[inline]
    pub fn process_sample(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        // 1. Split-Band De-Esser (only subtracts excess 5..9 kHz sibilance)
        if self.config.deesser_enabled && self.config.deesser_amount > 0.01 {
            let sib_l = process_biquad(l, &self.deess_bp, &mut self.deess_z1_l, &mut self.deess_z2_l);
            let sib_r = process_biquad(r, &self.deess_bp, &mut self.deess_z1_r, &mut self.deess_z2_r);
            let det = sib_l.abs().max(sib_r.abs());
            let coeff = if det > self.deess_env {
                self.deess_atk
            } else {
                self.deess_rel
            };
            self.deess_env = det + coeff * (self.deess_env - det);

            // Threshold scales from -18 dBFS (gentle) down to -34 dBFS (aggressive)
            let thresh_db = -18.0 - 16.0 * self.config.deesser_amount;
            let thresh_lin = db_to_linear(thresh_db);
            if self.deess_env > thresh_lin {
                let over_ratio = (self.deess_env / thresh_lin).min(12.0);
                let max_cut = 0.85 * self.config.deesser_amount;
                let cut = ((1.0 - 1.0 / over_ratio) * (0.65 + 0.35 * self.config.deesser_amount))
                    .clamp(0.0, max_cut);
                l -= sib_l * cut;
                r -= sib_r * cut;
            }
        }

        // 2. Smooth Bass Enhancer (85 Hz low-shelf with soft harmonic glue)
        let bm = self.bass_mix.next_sample();
        if bm > 1e-4 {
            let bl = process_biquad(l, &self.bass_shelf, &mut self.bass_z1_l, &mut self.bass_z2_l);
            let br = process_biquad(r, &self.bass_shelf, &mut self.bass_z1_r, &mut self.bass_z2_r);
            l = l + (bl - l) * bm;
            r = r + (br - r) * bm;
        }

        // 3. Mid/Side Stereo Width
        let w = self.width_smoother.next_sample();
        if (w - 1.0).abs() > 1e-4 {
            let mid = 0.5 * (l + r);
            let side = 0.5 * (l - r) * w;
            l = mid + side;
            r = mid - side;
        }

        (l, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn test_deesser_tames_sibilance_and_preserves_voice_body() {
        let sr = 48_000.0;
        let mut enh = ChannelEnhancer::new(sr);
        enh.set_config(ChannelEnhancerConfig {
            deesser_enabled: true,
            deesser_amount: 0.8,
            bass_boost_db: 0.0,
            stereo_width: 1.0,
        });

        // Loud 6.5 kHz sibilance should be noticeably attenuated
        let mut sib_in_sq = 0.0_f32;
        let mut sib_out_sq = 0.0_f32;
        for i in 0..4800 {
            let x = (TAU * 6500.0 * i as f32 / sr).sin() * 0.4;
            let (yl, _) = enh.process_sample(x, x);
            assert!(yl.is_finite());
            if i >= 1200 {
                sib_in_sq += x * x;
                sib_out_sq += yl * yl;
            }
        }
        let sib_db = 10.0 * (sib_out_sq / sib_in_sq).log10();
        assert!(
            sib_db < -3.0,
            "Expected De-Esser to cut 6.5 kHz sibilance by >3 dB, got {:.2} dB",
            sib_db
        );

        // 300 Hz vocal fundamental should remain almost untouched
        let mut body_in_sq = 0.0_f32;
        let mut body_out_sq = 0.0_f32;
        let mut enh2 = ChannelEnhancer::new(sr);
        enh2.set_config(ChannelEnhancerConfig {
            deesser_enabled: true,
            deesser_amount: 0.8,
            bass_boost_db: 0.0,
            stereo_width: 1.0,
        });
        for i in 0..4800 {
            let x = (TAU * 300.0 * i as f32 / sr).sin() * 0.4;
            let (yl, _) = enh2.process_sample(x, x);
            if i >= 1200 {
                body_in_sq += x * x;
                body_out_sq += yl * yl;
            }
        }
        let body_db = 10.0 * (body_out_sq / body_in_sq).log10();
        assert!(
            body_db.abs() < 0.8,
            "Expected De-Esser to preserve 300 Hz voice body within ±0.8 dB, got {:.2} dB",
            body_db
        );
    }

    #[test]
    fn test_bass_boost_and_stereo_width() {
        let sr = 48_000.0;
        let mut enh = ChannelEnhancer::new(sr);
        enh.set_config(ChannelEnhancerConfig {
            deesser_enabled: false,
            deesser_amount: 0.0,
            bass_boost_db: 6.0,
            stereo_width: 0.0, // mono collapse
        });

        let mut in_sq = 0.0_f32;
        let mut out_sq = 0.0_f32;
        let mut max_lr_diff = 0.0_f32;
        for i in 0..4800 {
            let l = (TAU * 60.0 * i as f32 / sr).sin() * 0.25;
            let r = 0.0;
            let (yl, yr) = enh.process_sample(l, r);
            if i >= 2400 {
                in_sq += (0.5 * l) * (0.5 * l);
                out_sq += yl * yl;
                max_lr_diff = max_lr_diff.max((yl - yr).abs());
            }
        }
        let boost_db = 10.0 * (out_sq / in_sq).log10();
        assert!(
            boost_db > 3.5,
            "Expected +6 dB bass shelf to boost 60 Hz by >3.5 dB, got {:.2} dB",
            boost_db
        );
        assert!(
            max_lr_diff < 1e-4,
            "Expected stereo_width=0.0 to collapse to mono, max diff = {}",
            max_lr_diff
        );
    }
}
