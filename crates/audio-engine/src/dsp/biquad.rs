use std::f32::consts::PI;

use crate::dsp::smoother::OnePoleSmoother;
use crate::protocol::{BiquadCoeffs, EqBandConfig, FilterType, NUM_EQ_BANDS};

/// Compute normalized biquad filter coefficients (RBJ Audio EQ Cookbook) on the control thread.
/// Never call this inside the real-time audio callback.
pub fn compute_biquad_coeffs(band: &EqBandConfig, sample_rate: f32) -> BiquadCoeffs {
    if !band.enabled {
        return BiquadCoeffs::BYPASS;
    }

    let sr = sample_rate.max(8000.0);
    let freq = band.freq_hz.clamp(20.0, sr * 0.46);
    let q = band.q.clamp(0.15, 18.0);
    let gain_db = band.gain_db.clamp(-24.0, 24.0);

    let w0 = 2.0 * PI * freq / sr;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();
    let alpha = sin_w0 / (2.0 * q);
    let a = 10.0_f32.powf(gain_db / 40.0);

    let (b0, b1, b2, a0, a1, a2) = match band.filter_type {
        FilterType::LowPass => {
            let b0 = (1.0 - cos_w0) * 0.5;
            let b1 = 1.0 - cos_w0;
            let b2 = (1.0 - cos_w0) * 0.5;
            let a0 = 1.0 + alpha;
            let a1 = -2.0 * cos_w0;
            let a2 = 1.0 - alpha;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::HighPass => {
            let b0 = (1.0 + cos_w0) * 0.5;
            let b1 = -(1.0 + cos_w0);
            let b2 = (1.0 + cos_w0) * 0.5;
            let a0 = 1.0 + alpha;
            let a1 = -2.0 * cos_w0;
            let a2 = 1.0 - alpha;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::Peaking => {
            let b0 = 1.0 + alpha * a;
            let b1 = -2.0 * cos_w0;
            let b2 = 1.0 - alpha * a;
            let a0 = 1.0 + alpha / a;
            let a1 = -2.0 * cos_w0;
            let a2 = 1.0 - alpha / a;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::LowShelf => {
            let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
            let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
            let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
            let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
            let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
            let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
            let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
            (b0, b1, b2, a0, a1, a2)
        }
        FilterType::HighShelf => {
            let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
            let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
            let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
            let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
            let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
            let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
            let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;
            (b0, b1, b2, a0, a1, a2)
        }
    };

    if a0.abs() < 1e-12 || !a0.is_finite() {
        return BiquadCoeffs::BYPASS;
    }

    let inv_a0 = 1.0 / a0;
    let coeffs = BiquadCoeffs {
        b0: b0 * inv_a0,
        b1: b1 * inv_a0,
        b2: b2 * inv_a0,
        a1: a1 * inv_a0,
        a2: a2 * inv_a0,
    };

    if coeffs.b0.is_finite()
        && coeffs.b1.is_finite()
        && coeffs.b2.is_finite()
        && coeffs.a1.is_finite()
        && coeffs.a2.is_finite()
    {
        coeffs
    } else {
        BiquadCoeffs::BYPASS
    }
}

/// Evaluate exact frequency response magnitude in dB at `freq_hz`.
pub fn magnitude_response_db(coeffs: &BiquadCoeffs, freq_hz: f32, sample_rate: f32) -> f32 {
    let w = 2.0 * PI * freq_hz / sample_rate;
    let cos_w = w.cos();
    let sin_w = w.sin();
    let cos_2w = (2.0 * w).cos();
    let sin_2w = (2.0 * w).sin();

    let num_re = coeffs.b0 + coeffs.b1 * cos_w + coeffs.b2 * cos_2w;
    let num_im = -(coeffs.b1 * sin_w + coeffs.b2 * sin_2w);
    let den_re = 1.0 + coeffs.a1 * cos_w + coeffs.a2 * cos_2w;
    let den_im = -(coeffs.a1 * sin_w + coeffs.a2 * sin_2w);

    let num_mag_sq = num_re * num_re + num_im * num_im;
    let den_mag_sq = (den_re * den_re + den_im * den_im).max(1e-18);
    10.0 * (num_mag_sq / den_mag_sq).max(1e-12).log10()
}

/// Stereo Transposed Direct Form II Biquad filter with smoothed coefficient transitions.
#[derive(Debug, Clone)]
pub struct BiquadStereo {
    enabled: bool,
    b0: OnePoleSmoother,
    b1: OnePoleSmoother,
    b2: OnePoleSmoother,
    a1: OnePoleSmoother,
    a2: OnePoleSmoother,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
}

impl BiquadStereo {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            enabled: false,
            b0: OnePoleSmoother::new(1.0, 8.0, sample_rate),
            b1: OnePoleSmoother::new(0.0, 8.0, sample_rate),
            b2: OnePoleSmoother::new(0.0, 8.0, sample_rate),
            a1: OnePoleSmoother::new(0.0, 8.0, sample_rate),
            a2: OnePoleSmoother::new(0.0, 8.0, sample_rate),
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.b0.set_time_ms(8.0, sample_rate);
        self.b1.set_time_ms(8.0, sample_rate);
        self.b2.set_time_ms(8.0, sample_rate);
        self.a1.set_time_ms(8.0, sample_rate);
        self.a2.set_time_ms(8.0, sample_rate);
    }

    pub fn set_coeffs(&mut self, enabled: bool, coeffs: BiquadCoeffs) {
        self.enabled = enabled;
        let target = if enabled { coeffs } else { BiquadCoeffs::BYPASS };
        self.b0.set_target(target.b0);
        self.b1.set_target(target.b1);
        self.b2.set_target(target.b2);
        self.a1.set_target(target.a1);
        self.a2.set_target(target.a2);
    }

    pub fn snap_coeffs(&mut self, enabled: bool, coeffs: BiquadCoeffs) {
        self.enabled = enabled;
        let target = if enabled { coeffs } else { BiquadCoeffs::BYPASS };
        self.b0.snap(target.b0);
        self.b1.snap(target.b1);
        self.b2.snap(target.b2);
        self.a1.snap(target.a1);
        self.a2.snap(target.a2);
        self.reset_state();
    }

    pub fn reset_state(&mut self) {
        self.z1_l = 0.0;
        self.z2_l = 0.0;
        self.z1_r = 0.0;
        self.z2_r = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, x_l: f32, x_r: f32) -> (f32, f32) {
        let b0 = self.b0.next_sample();
        let b1 = self.b1.next_sample();
        let b2 = self.b2.next_sample();
        let a1 = self.a1.next_sample();
        let a2 = self.a2.next_sample();

        // Transposed Direct Form II:
        // y[n] = b0*x[n] + z1[n-1]
        // z1[n] = b1*x[n] - a1*y[n] + z2[n-1]
        // z2[n] = b2*x[n] - a2*y[n]
        let y_l = b0 * x_l + self.z1_l;
        self.z1_l = b1 * x_l - a1 * y_l + self.z2_l;
        self.z2_l = b2 * x_l - a2 * y_l;

        let y_r = b0 * x_r + self.z1_r;
        self.z1_r = b1 * x_r - a1 * y_r + self.z2_r;
        self.z2_r = b2 * x_r - a2 * y_r;

        // Guard against NaN/Inf runaway
        if !y_l.is_finite() || !y_r.is_finite() {
            self.reset_state();
            return (x_l, x_r);
        }

        (y_l, y_r)
    }
}

#[derive(Debug, Clone)]
pub struct ParametricEq {
    pub enabled: bool,
    bands: [BiquadStereo; NUM_EQ_BANDS],
}

impl ParametricEq {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            enabled: true,
            bands: core::array::from_fn(|_| BiquadStereo::new(sample_rate)),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        for band in &mut self.bands {
            band.set_sample_rate(sample_rate);
        }
    }

    pub fn set_band(&mut self, index: usize, enabled: bool, coeffs: BiquadCoeffs) {
        if let Some(band) = self.bands.get_mut(index) {
            band.set_coeffs(enabled, coeffs);
        }
    }

    pub fn snap_band(&mut self, index: usize, enabled: bool, coeffs: BiquadCoeffs) {
        if let Some(band) = self.bands.get_mut(index) {
            band.snap_coeffs(enabled, coeffs);
        }
    }

    #[inline]
    pub fn process_sample(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        if !self.enabled {
            return (l, r);
        }
        for band in &mut self.bands {
            (l, r) = band.process_sample(l, r);
        }
        (l, r)
    }
}
