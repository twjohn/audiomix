use std::f32::consts::TAU;

use crate::dsp::smoother::OnePoleSmoother;
use crate::protocol::{SpatialConfig, SpatialMode};

const ITD_BUF_LEN: usize = 64; // Up to ~1.3 ms at 48 kHz (head ITD is ~0.25-0.65 ms)
const STAGE_BUF_LEN: usize = 2048; // Up to ~42 ms at 48 kHz for early virtual room reflections

/// Zero-allocation per-channel Headphone Spatial Audio processor (Binaural Crossfeed & Virtual Stage).
///
/// Supports three acoustic modes:
/// - `StudioCrossfeed`: Natural Bauer/Linkwitz-style headphone crossfeed with interaural time delay
///   (~280 us) and head-shadow low-pass (~750 Hz) to eliminate in-head listening fatigue.
/// - `FpsWideStage`: Tight centered sub-bass (<140 Hz) + widened directional mid/high stage +
///   subtle out-of-head binaural cues and crisp pinna presence for competitive gaming.
/// - `Cinema`: Virtual nearfield room stage with decorrelated damped early reflections (6-20 ms)
///   and spacious stereo bloom for movies and RPG soundtracks.
///
/// Strictly lock-free and allocation-free on the real-time audio thread; when disabled and settled,
/// acts as a bit-exact zero-cost passthrough.
#[derive(Debug, Clone)]
pub struct SpatialProcessor {
    config: SpatialConfig,
    sample_rate: f32,
    wet_smoother: OnePoleSmoother,

    // ITD crossfeed delay line
    itd_l: [f32; ITD_BUF_LEN],
    itd_r: [f32; ITD_BUF_LEN],
    itd_pos: usize,
    itd_delay_samples: usize,

    // Head-shadow 1-pole low-pass on contralateral path
    shadow_alpha: f32,
    shadow_l: f32,
    shadow_r: f32,

    // Bass mono anchor 1-pole split (~140 Hz)
    bass_alpha: f32,
    bass_l: f32,
    bass_r: f32,

    // Decorrelated virtual stage early-reflection delay line
    stage_l: [f32; STAGE_BUF_LEN],
    stage_r: [f32; STAGE_BUF_LEN],
    stage_pos: usize,
    tap_samples: [usize; 4],
    damp_alpha: f32,
    damp_l: f32,
    damp_r: f32,
}

impl SpatialProcessor {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let mut s = Self {
            config: SpatialConfig::default(),
            sample_rate: sr,
            wet_smoother: OnePoleSmoother::new(0.0, 15.0, sr),
            itd_l: [0.0; ITD_BUF_LEN],
            itd_r: [0.0; ITD_BUF_LEN],
            itd_pos: 0,
            itd_delay_samples: 14,
            shadow_alpha: 0.1,
            shadow_l: 0.0,
            shadow_r: 0.0,
            bass_alpha: 0.02,
            bass_l: 0.0,
            bass_r: 0.0,
            stage_l: [0.0; STAGE_BUF_LEN],
            stage_r: [0.0; STAGE_BUF_LEN],
            stage_pos: 0,
            tap_samples: [317, 541, 751, 953],
            damp_alpha: 0.4,
            damp_l: 0.0,
            damp_r: 0.0,
        };
        s.update_derived();
        s
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.wet_smoother.set_time_ms(15.0, self.sample_rate);
        self.update_derived();
    }

    pub fn set_config(&mut self, config: SpatialConfig) {
        self.config = SpatialConfig {
            enabled: config.enabled,
            mode: config.mode,
            immersion: config.immersion.clamp(0.0, 1.0),
            distance: config.distance.clamp(0.0, 1.0),
        };
        self.wet_smoother
            .set_target(if self.config.enabled { 1.0 } else { 0.0 });
        self.update_derived();
    }

    fn update_derived(&mut self) {
        let sr = self.sample_rate;
        let (itd_ms, shadow_hz) = match self.config.mode {
            SpatialMode::StudioCrossfeed => (0.28 + 0.14 * self.config.distance, 760.0),
            SpatialMode::FpsWideStage => (0.22 + 0.12 * self.config.distance, 1050.0),
            SpatialMode::Cinema => (0.32 + 0.16 * self.config.distance, 880.0),
        };
        self.itd_delay_samples = ((itd_ms * 0.001 * sr).round() as usize).clamp(4, ITD_BUF_LEN - 2);

        let lp_alpha = |hz: f32| -> f32 {
            let x = (-TAU * hz / sr).exp();
            (1.0 - x).clamp(0.001, 0.999)
        };
        self.shadow_alpha = lp_alpha(shadow_hz);
        self.bass_alpha = lp_alpha(140.0);
        self.damp_alpha = lp_alpha(4400.0 - 1400.0 * self.config.distance);

        // Scale prime-spaced early reflection taps with virtual room distance
        let dist_scale = 0.65 + 0.70 * self.config.distance;
        let base_ms = [6.7_f32, 11.3, 15.7, 20.1];
        for (i, ms) in base_ms.iter().enumerate() {
            let samp = ((*ms * dist_scale) * 0.001 * sr).round() as usize;
            self.tap_samples[i] = samp.clamp(32, STAGE_BUF_LEN - 2);
        }
    }

    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let wet = self.wet_smoother.next_sample();
        if !self.config.enabled && wet <= 1e-5 {
            return (l, r);
        }

        // 1. Write current stereo sample into short ITD delay line
        let itd_idx = self.itd_pos;
        self.itd_l[itd_idx] = l;
        self.itd_r[itd_idx] = r;
        let itd_read = (itd_idx + ITD_BUF_LEN - self.itd_delay_samples) & (ITD_BUF_LEN - 1);
        let delayed_l = self.itd_l[itd_read];
        let delayed_r = self.itd_r[itd_read];
        self.itd_pos = (itd_idx + 1) & (ITD_BUF_LEN - 1);

        // 2. Head-shadow low-pass filter on delayed contralateral paths
        self.shadow_l += self.shadow_alpha * (delayed_l - self.shadow_l);
        self.shadow_r += self.shadow_alpha * (delayed_r - self.shadow_r);

        // 3. Bass mono anchor split (<140 Hz stays solid & centered)
        self.bass_l += self.bass_alpha * (l - self.bass_l);
        self.bass_r += self.bass_alpha * (r - self.bass_r);
        let bass_mono = 0.5 * (self.bass_l + self.bass_r);
        let hi_l = l - self.bass_l;
        let hi_r = r - self.bass_r;

        // 4. Write high-passed stereo into decorrelated early-reflection stage buffer
        let st_idx = self.stage_pos;
        self.stage_l[st_idx] = hi_l;
        self.stage_r[st_idx] = hi_r;
        let read_stage = |buf: &[f32; STAGE_BUF_LEN], tap: usize| -> f32 {
            buf[(st_idx + STAGE_BUF_LEN - tap) & (STAGE_BUF_LEN - 1)]
        };
        let t0_l = read_stage(&self.stage_l, self.tap_samples[0]);
        let t1_r = read_stage(&self.stage_r, self.tap_samples[1]);
        let t2_l = read_stage(&self.stage_l, self.tap_samples[2]);
        let t3_r = read_stage(&self.stage_r, self.tap_samples[3]);
        let t0_r = read_stage(&self.stage_r, self.tap_samples[0]);
        let t1_l = read_stage(&self.stage_l, self.tap_samples[1]);
        let t2_r = read_stage(&self.stage_r, self.tap_samples[2]);
        let t3_l = read_stage(&self.stage_l, self.tap_samples[3]);
        self.stage_pos = (st_idx + 1) & (STAGE_BUF_LEN - 1);

        // Opposite-polarity early reflections widen stage without adding comb-filter mud
        let raw_er_l = t0_l * 0.34 - t1_r * 0.28 + t2_r * 0.22 - t3_l * 0.16;
        let raw_er_r = t0_r * 0.34 - t1_l * 0.28 + t2_l * 0.22 - t3_r * 0.16;
        self.damp_l += self.damp_alpha * (raw_er_l - self.damp_l);
        self.damp_r += self.damp_alpha * (raw_er_r - self.damp_r);

        let imm = self.config.immersion;
        let dist = self.config.distance;

        let (proc_l, proc_r) = match self.config.mode {
            SpatialMode::StudioCrossfeed => {
                // Authentic nearfield monitor crossfeed: direct + delayed head-shadowed opposite ear
                let cf = 0.12 + 0.26 * imm;
                let norm = 1.0 / (1.0 + cf * 0.55);
                let er = 0.04 * dist;
                (
                    (l + self.shadow_r * cf + self.damp_l * er) * norm,
                    (r + self.shadow_l * cf + self.damp_r * er) * norm,
                )
            }
            SpatialMode::FpsWideStage => {
                // Out-of-head tactical stage: centered punchy bass, expanded directional side cues,
                // and subtle contralateral ITD anchoring for front/side localization
                let mid = 0.5 * (hi_l + hi_r);
                let side = 0.5 * (hi_l - hi_r) * (1.0 + 0.58 * imm);
                let cf = 0.08 + 0.10 * dist;
                let er = 0.08 * imm + 0.10 * dist;
                let wl = bass_mono + (mid + side) + self.shadow_r * cf + self.damp_l * er;
                let wr = bass_mono + (mid - side) + self.shadow_l * cf + self.damp_r * er;
                let norm = 1.0 / (1.0 + 0.18 * imm + 0.08 * dist);
                (wl * norm, wr * norm)
            }
            SpatialMode::Cinema => {
                // Lush virtual theater stage with broader early-reflection room envelopment
                let mid = 0.5 * (hi_l + hi_r);
                let side = 0.5 * (hi_l - hi_r) * (1.0 + 0.45 * imm);
                let cf = 0.14 + 0.12 * imm;
                let er = 0.14 * imm + 0.22 * dist;
                let wl = bass_mono + (mid + side) + self.shadow_r * cf + self.damp_l * er;
                let wr = bass_mono + (mid - side) + self.shadow_l * cf + self.damp_r * er;
                let norm = 1.0 / (1.0 + 0.22 * imm + 0.14 * dist);
                (wl * norm, wr * norm)
            }
        };

        let out_l = l + (proc_l - l) * wet;
        let out_r = r + (proc_r - r) * wet;
        (out_l, out_r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spatial_audio_bypass_crossfeed_and_wide_stage() {
        let sr = 48_000.0;
        let mut sp = SpatialProcessor::new(sr);

        // 1. Default OFF must be bit-exact passthrough
        let (bl, br) = sp.process_sample(0.42, -0.17);
        assert_eq!(bl, 0.42);
        assert_eq!(br, -0.17);

        // 2. StudioCrossfeed must bleed delayed head-shadowed left signal into right ear
        sp.set_config(SpatialConfig {
            enabled: true,
            mode: SpatialMode::StudioCrossfeed,
            immersion: 0.8,
            distance: 0.4,
        });
        let mut max_right = 0.0_f32;
        for i in 0..4000 {
            let s = ((i as f32) * 300.0 / sr * TAU).sin() * 0.5;
            let (ol, or) = sp.process_sample(s, 0.0);
            assert!(ol.is_finite() && or.is_finite());
            max_right = max_right.max(or.abs());
        }
        assert!(
            max_right > 0.05 && max_right < 0.35,
            "Expected natural crossfeed bleed into right ear, got {max_right}"
        );

        // 3. FpsWideStage & Cinema must stay finite and bounded
        for mode in [SpatialMode::FpsWideStage, SpatialMode::Cinema] {
            sp.set_config(SpatialConfig {
                enabled: true,
                mode,
                immersion: 0.75,
                distance: 0.5,
            });
            for i in 0..4000 {
                let sl = ((i as f32) * 440.0 / sr * TAU).sin() * 0.45;
                let sr_in = ((i as f32) * 554.37 / sr * TAU).sin() * 0.45;
                let (ol, or) = sp.process_sample(sl, sr_in);
                assert!(ol.is_finite() && or.is_finite());
                assert!(ol.abs() < 1.5 && or.abs() < 1.5);
            }
        }
    }
}
