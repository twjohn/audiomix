use crate::dsp::smoother::{db_to_linear, linear_to_db};
use crate::protocol::{CompressorConfig, GateConfig, LimiterConfig};

#[inline]
fn time_ms_to_coeff(ms: f32, sample_rate: f32) -> f32 {
    let secs = ms.max(0.1) * 0.001;
    (-1.0 / (secs * sample_rate.max(8000.0))).exp()
}

/// Stereo linked Noise Gate with hysteresis and hold time.
#[derive(Debug, Clone)]
pub struct NoiseGate {
    config: GateConfig,
    sample_rate: f32,
    attack_coeff: f32,
    release_coeff: f32,
    hold_samples: u32,
    hold_counter: u32,
    open: bool,
    gain: f32,
    range_linear: f32,
}

impl NoiseGate {
    pub fn new(sample_rate: f32) -> Self {
        let mut g = Self {
            config: GateConfig::default(),
            sample_rate,
            attack_coeff: 0.0,
            release_coeff: 0.0,
            hold_samples: 0,
            hold_counter: 0,
            open: true,
            gain: 1.0,
            range_linear: 0.0,
        };
        g.set_config(GateConfig::default());
        g
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.update_derived();
    }

    pub fn set_config(&mut self, config: GateConfig) {
        self.config = config;
        self.update_derived();
    }

    fn update_derived(&mut self) {
        self.attack_coeff = time_ms_to_coeff(self.config.attack_ms, self.sample_rate);
        self.release_coeff = time_ms_to_coeff(self.config.release_ms, self.sample_rate);
        self.hold_samples = ((self.config.hold_ms.max(0.0) * 0.001) * self.sample_rate) as u32;
        self.range_linear = if self.config.range_db <= -80.0 {
            0.0
        } else {
            db_to_linear(self.config.range_db)
        };
    }

    #[inline]
    pub fn is_open(&self) -> bool {
        !self.config.enabled || self.open
    }

    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.config.enabled {
            self.open = true;
            self.gain = 1.0;
            return (l, r);
        }

        let level_db = linear_to_db(l.abs().max(r.abs()));
        let open_thresh = self.config.threshold_db;
        let close_thresh = open_thresh - 2.5; // Hysteresis prevents rapid chatter

        if level_db >= open_thresh {
            self.open = true;
            self.hold_counter = self.hold_samples;
        } else if self.open {
            if self.hold_counter > 0 {
                self.hold_counter -= 1;
            } else if level_db < close_thresh {
                self.open = false;
            }
        }

        let target = if self.open { 1.0 } else { self.range_linear };
        let coeff = if target > self.gain {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.gain = target + coeff * (self.gain - target);

        (l * self.gain, r * self.gain)
    }
}

/// Stereo feed-forward Dynamics Compressor with soft knee and live gain reduction reporting.
#[derive(Debug, Clone)]
pub struct Compressor {
    config: CompressorConfig,
    sample_rate: f32,
    attack_coeff: f32,
    release_coeff: f32,
    makeup_linear: f32,
    env_db: f32,
    last_gr_db: f32,
}

impl Compressor {
    pub fn new(sample_rate: f32) -> Self {
        let mut c = Self {
            config: CompressorConfig::default(),
            sample_rate,
            attack_coeff: 0.0,
            release_coeff: 0.0,
            makeup_linear: 1.0,
            env_db: 0.0,
            last_gr_db: 0.0,
        };
        c.set_config(CompressorConfig::default());
        c
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.update_derived();
    }

    pub fn set_config(&mut self, config: CompressorConfig) {
        self.config = config;
        self.update_derived();
    }

    fn update_derived(&mut self) {
        self.attack_coeff = time_ms_to_coeff(self.config.attack_ms.max(0.5), self.sample_rate);
        self.release_coeff = time_ms_to_coeff(self.config.release_ms.max(5.0), self.sample_rate);
        self.makeup_linear = db_to_linear(self.config.makeup_db.clamp(-12.0, 24.0));
    }

    /// Returns current gain reduction in negative dB (e.g., `-4.2`).
    #[inline]
    pub fn gain_reduction_db(&self) -> f32 {
        if self.config.enabled {
            self.last_gr_db
        } else {
            0.0
        }
    }

    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.config.enabled {
            self.last_gr_db = 0.0;
            return (l, r);
        }

        let input_db = linear_to_db(l.abs().max(r.abs()));
        let thresh = self.config.threshold_db;
        let ratio = self.config.ratio.max(1.0);
        let knee = 3.0_f32;
        let half_knee = knee * 0.5;

        let over = input_db - thresh;
        let target_gr_db = if over <= -half_knee {
            0.0
        } else if over < half_knee {
            let x = over + half_knee;
            (1.0 / ratio - 1.0) * (x * x) / (2.0 * knee)
        } else {
            (1.0 / ratio - 1.0) * over
        };

        // target_gr_db <= 0.0; more negative means deeper compression (attack)
        let coeff = if target_gr_db < self.env_db {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.env_db = target_gr_db + coeff * (self.env_db - target_gr_db);
        self.last_gr_db = self.env_db;

        let gain = db_to_linear(self.env_db) * self.makeup_linear;
        (l * gain, r * gain)
    }
}

const LIMITER_MAX_LOOKAHEAD: usize = 128;

/// Transparent stereo lookahead brickwall peak limiter (zero RT heap allocation).
/// Delays audio by ~1.5 ms so the gain envelope glides smoothly down BEFORE a loud peak
/// arrives at the output, eliminating single-sample corner-clipping distortion on EQ boosts.
#[derive(Debug, Clone)]
pub struct Limiter {
    config: LimiterConfig,
    sample_rate: f32,
    ceiling_linear: f32,
    attack_coeff: f32,
    release_coeff: f32,
    gain: f32,
    lookahead_samples: usize,
    delay_l: [f32; LIMITER_MAX_LOOKAHEAD],
    delay_r: [f32; LIMITER_MAX_LOOKAHEAD],
    delay_pos: usize,
}

impl Limiter {
    pub fn new(sample_rate: f32) -> Self {
        let mut l = Self {
            config: LimiterConfig::default(),
            sample_rate,
            ceiling_linear: db_to_linear(-0.5),
            attack_coeff: 0.0,
            release_coeff: 0.0,
            gain: 1.0,
            lookahead_samples: 72,
            delay_l: [0.0; LIMITER_MAX_LOOKAHEAD],
            delay_r: [0.0; LIMITER_MAX_LOOKAHEAD],
            delay_pos: 0,
        };
        l.set_config(LimiterConfig::default());
        l
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.update_derived();
    }

    pub fn set_config(&mut self, config: LimiterConfig) {
        self.config = config;
        self.update_derived();
    }

    fn update_derived(&mut self) {
        self.ceiling_linear = db_to_linear(self.config.ceiling_db.clamp(-12.0, 0.0));
        // 1.5 ms lookahead & matched smooth attack prevents hard waveform corners
        let la = ((self.sample_rate * 0.0015).round() as usize).clamp(16, LIMITER_MAX_LOOKAHEAD - 1);
        self.lookahead_samples = la;
        self.attack_coeff = time_ms_to_coeff(0.5, self.sample_rate);
        self.release_coeff = time_ms_to_coeff(self.config.release_ms.max(10.0), self.sample_rate);
    }

    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.config.enabled {
            return (l, r);
        }

        // Write incoming sample into fixed lookahead ring & read delayed sample
        let write_idx = self.delay_pos;
        let read_idx =
            (write_idx + LIMITER_MAX_LOOKAHEAD - self.lookahead_samples) % LIMITER_MAX_LOOKAHEAD;
        let dl = self.delay_l[read_idx];
        let dr = self.delay_r[read_idx];
        self.delay_l[write_idx] = l;
        self.delay_r[write_idx] = r;
        self.delay_pos = (write_idx + 1) % LIMITER_MAX_LOOKAHEAD;

        // Track peak across incoming (lookahead) AND delayed samples so peaks never overshoot
        let peak = l.abs().max(r.abs()).max(dl.abs().max(dr.abs()));
        let desired_gain = if peak > self.ceiling_linear && peak > 1e-9 {
            self.ceiling_linear / peak
        } else {
            1.0
        };

        // Smooth fast attack during lookahead window, transparent exponential release
        if desired_gain < self.gain {
            self.gain = desired_gain + self.attack_coeff * (self.gain - desired_gain);
            // Guarantee delayed sample strictly respects the ceiling without hard clipping
            let dl_peak = dl.abs().max(dr.abs());
            if dl_peak * self.gain > self.ceiling_linear && dl_peak > 1e-9 {
                self.gain = self.ceiling_linear / dl_peak;
            }
        } else {
            self.gain = desired_gain + self.release_coeff * (self.gain - desired_gain);
        }

        let out_l = (dl * self.gain).clamp(-self.ceiling_linear, self.ceiling_linear);
        let out_r = (dr * self.gain).clamp(-self.ceiling_linear, self.ceiling_linear);
        (out_l, out_r)
    }
}
