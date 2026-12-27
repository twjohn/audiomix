use crate::dsp::smoother::{db_to_linear, linear_to_db};
use crate::protocol::AutoLevelerConfig;

#[inline]
fn time_ms_to_coeff(ms: f32, sample_rate: f32) -> f32 {
    let secs = ms.max(1.0) * 0.001;
    (-1.0 / (secs * sample_rate.max(8000.0))).exp()
}

/// Zero-allocation stereo RMS Auto-Leveler (AGC) with noise-floor freeze.
///
/// Tracks short-term stereo RMS energy (~300 ms window) and smoothly guides active audio
/// toward `target_db` (e.g. `-18 dBFS`) within `[-12 dB, +max_boost_db]`.
/// When signal energy drops below the noise-floor gate (`-52 dBFS`), gain holds briefly
/// then gently relaxes toward `0 dB` so quiet pauses never pump background room noise.
#[derive(Debug, Clone)]
pub struct AutoLeveler {
    config: AutoLevelerConfig,
    sample_rate: f32,
    rms_coeff: f32,
    activity_coeff: f32,
    attack_coeff: f32,
    release_coeff: f32,
    relax_coeff: f32,
    rms_sq: f32,
    activity_env: f32,
    current_gain_db: f32,
    hold_samples: u32,
    hold_counter: u32,
}

impl AutoLeveler {
    pub fn new(sample_rate: f32) -> Self {
        let mut s = Self {
            config: AutoLevelerConfig::default(),
            sample_rate: sample_rate.max(8000.0),
            rms_coeff: 0.0,
            activity_coeff: 0.0,
            attack_coeff: 0.0,
            release_coeff: 0.0,
            relax_coeff: 0.0,
            rms_sq: 0.0,
            activity_env: 0.0,
            current_gain_db: 0.0,
            hold_samples: 0,
            hold_counter: 0,
        };
        s.update_derived();
        s
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.update_derived();
    }

    pub fn set_config(&mut self, config: AutoLevelerConfig) {
        self.config = AutoLevelerConfig {
            enabled: config.enabled,
            target_db: config.target_db.clamp(-30.0, -8.0),
            max_boost_db: config.max_boost_db.clamp(0.0, 18.0),
        };
        if !self.config.enabled {
            self.current_gain_db = 0.0;
        }
    }

    fn update_derived(&mut self) {
        self.rms_coeff = time_ms_to_coeff(300.0, self.sample_rate);
        // Fast ~25 ms activity detector freezes AGC immediately when speech/audio stops
        // so the slower 300 ms RMS tail never tricks the leveler into boosting silence.
        self.activity_coeff = time_ms_to_coeff(25.0, self.sample_rate);
        // Faster downward cut (~110 ms) to tame sudden shouting; smooth upward boost (~650 ms)
        self.attack_coeff = time_ms_to_coeff(110.0, self.sample_rate);
        self.release_coeff = time_ms_to_coeff(650.0, self.sample_rate);
        // Gentle drift back to 0 dB during prolonged silence (~2.0 s)
        self.relax_coeff = time_ms_to_coeff(2000.0, self.sample_rate);
        self.hold_samples = (0.35 * self.sample_rate) as u32;
    }

    #[inline]
    pub fn current_gain_db(&self) -> f32 {
        if self.config.enabled {
            self.current_gain_db
        } else {
            0.0
        }
    }

    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.config.enabled {
            self.current_gain_db = 0.0;
            return (l, r);
        }

        let l_clean = if l.is_finite() { l } else { 0.0 };
        let r_clean = if r.is_finite() { r } else { 0.0 };
        let peak = l_clean.abs().max(r_clean.abs());
        if !self.activity_env.is_finite() {
            self.activity_env = 0.0;
        }
        self.activity_env = if peak > self.activity_env {
            peak
        } else {
            peak + self.activity_coeff * (self.activity_env - peak)
        };
        let activity_db = linear_to_db(self.activity_env);

        const NOISE_FLOOR_DB: f32 = -50.0;
        const MAX_CUT_DB: f32 = -12.0;

        if activity_db >= NOISE_FLOOR_DB {
            let power = 0.5 * (l_clean * l_clean + r_clean * r_clean);
            if !self.rms_sq.is_finite() {
                self.rms_sq = power;
            } else {
                self.rms_sq = power + self.rms_coeff * (self.rms_sq - power);
            }
            if !self.rms_sq.is_finite() {
                self.rms_sq = 0.0;
            }
            let rms = self.rms_sq.max(1e-12).sqrt();
            let rms_db = linear_to_db(rms);

            self.hold_counter = self.hold_samples;
            let desired = (self.config.target_db - rms_db)
                .clamp(MAX_CUT_DB, self.config.max_boost_db);
            let coeff = if desired < self.current_gain_db {
                self.attack_coeff
            } else {
                self.release_coeff
            };
            self.current_gain_db = desired + coeff * (self.current_gain_db - desired);
        } else if self.hold_counter > 0 {
            self.hold_counter -= 1;
        } else {
            // Prolonged silence: slowly relax toward 0 dB without pumping room floor
            self.current_gain_db *= self.relax_coeff;
        }

        if !self.current_gain_db.is_finite() {
            self.current_gain_db = 0.0;
        }
        let gain = db_to_linear(self.current_gain_db);
        (l_clean * gain, r_clean * gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn test_auto_leveler_boosts_quiet_tames_loud_and_freezes_on_silence() {
        let sr = 48_000.0;
        let mut agc = AutoLeveler::new(sr);
        agc.set_config(AutoLevelerConfig {
            enabled: true,
            target_db: -18.0,
            max_boost_db: 12.0,
        });

        // 1. Feed a quiet -30 dBFS RMS sine wave for 2 seconds -> should boost strongly
        let quiet_amp = db_to_linear(-30.0) * core::f32::consts::SQRT_2;
        let mut last_out = 0.0_f32;
        for i in 0..(sr as usize * 2) {
            let s = ((i as f32) * 440.0 / sr * TAU).sin() * quiet_amp;
            let (ol, or) = agc.process_sample(s, s);
            assert!(ol.is_finite() && or.is_finite());
            last_out = ol;
        }
        let _ = last_out;
        let quiet_gain = agc.current_gain_db();
        assert!(
            quiet_gain > 7.5 && quiet_gain <= 12.05,
            "Expected quiet signal boost between +7.5 and +12 dB, got {quiet_gain:.2} dB"
        );

        // 2. Feed a loud -6 dBFS RMS sine wave for 1.5 seconds -> should cut below 0 dB
        let loud_amp = db_to_linear(-6.0) * core::f32::consts::SQRT_2;
        for i in 0..((sr * 1.5) as usize) {
            let s = ((i as f32) * 440.0 / sr * TAU).sin() * loud_amp;
            let (ol, or) = agc.process_sample(s, s);
            assert!(ol.is_finite() && or.is_finite());
        }
        let loud_gain = agc.current_gain_db();
        assert!(
            loud_gain < -6.0 && loud_gain >= -12.05,
            "Expected loud signal cut between -6 and -12 dB, got {loud_gain:.2} dB"
        );

        // 3. Feed pure silence (-80 dBFS noise floor) for 5 seconds -> should relax toward 0 dB, never boost
        for _ in 0..(sr as usize * 5) {
            let (ol, or) = agc.process_sample(0.0, 0.0);
            assert!(ol == 0.0 && or == 0.0);
        }
        let silent_gain = agc.current_gain_db();
        assert!(
            silent_gain.abs() < 3.0,
            "Expected silence gain to relax back near 0 dB, got {silent_gain:.2} dB"
        );
    }
}
