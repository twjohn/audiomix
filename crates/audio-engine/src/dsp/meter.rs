use crate::dsp::smoother::linear_to_db;
use crate::protocol::ChannelMeter;

/// Lock-free, zero-allocation stereo peak & RMS meter accumulator for the RT audio thread.
#[derive(Debug, Clone, Default)]
pub struct MeterAccumulator {
    peak_l: f32,
    peak_r: f32,
    sum_sq_l: f32,
    sum_sq_r: f32,
    count: u32,
    min_gr_db: f32,
    leveler_gain_db: f32,
    gate_open: bool,
    clipping: bool,
}

impl MeterAccumulator {
    pub fn new() -> Self {
        Self {
            gate_open: true,
            ..Self::default()
        }
    }

    #[inline]
    pub fn push(&mut self, l: f32, r: f32, gr_db: f32, leveler_gain_db: f32, gate_open: bool) {
        let al = l.abs();
        let ar = r.abs();
        if al > self.peak_l {
            self.peak_l = al;
        }
        if ar > self.peak_r {
            self.peak_r = ar;
        }
        if al >= 0.99 || ar >= 0.99 {
            self.clipping = true;
        }
        self.sum_sq_l += l * l;
        self.sum_sq_r += r * r;
        self.count += 1;
        if gr_db < self.min_gr_db {
            self.min_gr_db = gr_db;
        }
        self.leveler_gain_db = leveler_gain_db;
        self.gate_open = gate_open;
    }

    #[inline]
    pub fn take_snapshot(&mut self) -> ChannelMeter {
        let inv_n = if self.count > 0 {
            1.0 / (self.count as f32)
        } else {
            0.0
        };
        let rms_l = (self.sum_sq_l * inv_n).sqrt();
        let rms_r = (self.sum_sq_r * inv_n).sqrt();

        let meter = ChannelMeter {
            peak_l_db: linear_to_db(self.peak_l),
            peak_r_db: linear_to_db(self.peak_r),
            rms_l_db: linear_to_db(rms_l),
            rms_r_db: linear_to_db(rms_r),
            gain_reduction_db: self.min_gr_db,
            leveler_gain_db: self.leveler_gain_db,
            gate_open: self.gate_open,
            clipping: self.clipping,
        };

        self.peak_l = 0.0;
        self.peak_r = 0.0;
        self.sum_sq_l = 0.0;
        self.sum_sq_r = 0.0;
        self.count = 0;
        self.min_gr_db = 0.0;
        self.clipping = false;

        meter
    }
}
