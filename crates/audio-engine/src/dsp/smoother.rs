/// Convert decibels to linear amplitude. Values <= -96 dB snap to hard silence (0.0).
#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    if !db.is_finite() || db <= -96.0 {
        0.0
    } else {
        10.0_f32.powf(db * 0.05)
    }
}

/// Convert linear amplitude to decibels, floored at -96.0 dBFS.
#[inline]
pub fn linear_to_db(lin: f32) -> f32 {
    let a = lin.abs();
    if a <= 1.584_893_2e-5 {
        -96.0
    } else {
        20.0 * a.log10()
    }
}

/// Console logarithmic/dB fader taper:
/// - `0.0` maps to `-inf` (hard mute)
/// - `(0.0, 0.75]` maps smoothly from `-60.0 dB` to `0.0 dB` (unity detent at 75% travel)
/// - `(0.75, 1.0]` maps from `0.0 dB` to `+12.0 dB`
#[inline]
pub fn fader_to_db(pos: f32) -> f32 {
    let p = pos.clamp(0.0, 1.0);
    if p <= 0.0005 {
        f32::NEG_INFINITY
    } else if p <= 0.75 {
        let norm = p / 0.75;
        // Subtle power curve gives fine resolution near 0 dB while sweeping cleanly down to -60 dB
        -60.0 * (1.0 - norm.powf(0.55))
    } else {
        let norm = (p - 0.75) / 0.25;
        12.0 * norm
    }
}

#[inline]
pub fn fader_to_linear(pos: f32) -> f32 {
    db_to_linear(fader_to_db(pos))
}

/// Inverse of `fader_to_linear` for 0.0..=1.0 linear amplitudes (e.g., importing Sonar 0..1 volumes
/// where 1.0 = 0 dB -> 0.75 fader unity position).
#[inline]
pub fn linear_to_fader(lin: f32) -> f32 {
    if !lin.is_finite() || lin <= 0.001 {
        return 0.0;
    }
    let db = linear_to_db(lin);
    if db <= -60.0 {
        0.0
    } else if db <= 0.0 {
        let norm = (1.0 + db / 60.0).clamp(0.0, 1.0);
        0.75 * norm.powf(1.0 / 0.55)
    } else {
        (0.75 + 0.25 * (db / 12.0)).clamp(0.0, 1.0)
    }
}

/// Constant-power stereo pan law (-3 dB at center, unity at extremes).
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    let angle = (p + 1.0) * std::f32::consts::FRAC_PI_4;
    // Scale by sqrt(2) so pan=0.0 yields (1.0, 1.0) unity gain on stereo channels
    let norm = std::f32::consts::SQRT_2;
    ((angle.cos() * norm).min(1.0), (angle.sin() * norm).min(1.0))
}

/// ChatMix crossfader gains:
/// - `chatmix = 0.0` -> (1.0, 1.0)
/// - `chatmix < 0.0` (toward Game) -> attenuates Chat smoothly down to hard mute at -1.0
/// - `chatmix > 0.0` (toward Chat) -> attenuates Game smoothly down to hard mute at +1.0
#[inline]
pub fn chatmix_gains(chatmix: f32) -> (f32, f32) {
    let c = chatmix.clamp(-1.0, 1.0);
    let game_gain = if c > 0.0 {
        let atten = 1.0 - c;
        if atten <= 0.001 {
            0.0
        } else {
            db_to_linear(-48.0 * (1.0 - atten.powf(0.6)))
        }
    } else {
        1.0
    };

    let chat_gain = if c < 0.0 {
        let atten = 1.0 + c;
        if atten <= 0.001 {
            0.0
        } else {
            db_to_linear(-48.0 * (1.0 - atten.powf(0.6)))
        }
    } else {
        1.0
    };

    (game_gain, chat_gain)
}

/// One-pole exponential parameter smoother to eliminate zipper noise on gain/pan/mute changes.
#[derive(Debug, Clone, Copy)]
pub struct OnePoleSmoother {
    current: f32,
    target: f32,
    coeff: f32,
}

impl OnePoleSmoother {
    pub fn new(initial: f32, time_ms: f32, sample_rate: f32) -> Self {
        let mut s = Self {
            current: initial,
            target: initial,
            coeff: 0.0,
        };
        s.set_time_ms(time_ms, sample_rate);
        s
    }

    pub fn set_time_ms(&mut self, time_ms: f32, sample_rate: f32) {
        let tau_samples = (time_ms.max(0.5) * 0.001) * sample_rate.max(8000.0);
        // 3 time constants reach ~95% in `time_ms`
        self.coeff = (-3.0 / tau_samples).exp();
    }

    #[inline]
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    pub fn snap(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }

    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        self.current = self.target + self.coeff * (self.current - self.target);
        // Snap tiny denormal residuals when very close to target
        if (self.current - self.target).abs() < 1e-7 {
            self.current = self.target;
        }
        self.current
    }

    #[inline]
    pub fn current(&self) -> f32 {
        self.current
    }
}

/// Enable Flush-To-Zero (FTZ) and Denormals-Are-Zero (DAZ) CPU flags on the audio thread
/// to prevent decaying biquad filters from triggering CPU spikes.
pub fn enable_ftz_daz() {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        // Bit 15 = FTZ (0x8000), Bit 6 = DAZ (0x0040)
        let mut mxcsr: u32 = 0;
        core::arch::asm!("stmxcsr [{}]", in(reg) &mut mxcsr, options(nostack, preserves_flags));
        mxcsr |= 0x8040;
        core::arch::asm!("ldmxcsr [{}]", in(reg) &mxcsr, options(nostack, preserves_flags));
    }
}
