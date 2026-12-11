use ringbuf::{
    traits::{Consumer, Observer, Producer, Split},
    HeapCons, HeapProd, HeapRb,
};

/// Stereo interleaved adaptive resampler bridging an input audio callback (potentially at a
/// different sample rate or hardware clock, e.g. 44.1 kHz USB mic) into the 48 kHz mixer engine.
/// Uses a pre-allocated lock-free SPSC ring buffer and adaptive fractional linear interpolation
/// to absorb clock drift without audible clicks or heap allocations.
pub struct AdaptiveInputProducer {
    prod: HeapProd<f32>,
}

impl AdaptiveInputProducer {
    /// Push interleaved stereo float frames from the input device callback (RT-safe, zero alloc).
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

pub struct AdaptiveInputConsumer {
    cons: HeapCons<f32>,
    nominal_ratio: f64,
    phase: f64,
    prev_l: f32,
    prev_r: f32,
    curr_l: f32,
    curr_r: f32,
    primed: bool,
    target_fill_frames: usize,
}

impl AdaptiveInputConsumer {
    /// Create a matched lock-free producer/consumer pair with pre-allocated capacity.
    pub fn pair(
        input_rate: u32,
        output_rate: u32,
        capacity_frames: usize,
    ) -> (AdaptiveInputProducer, Self) {
        let cap_samples = capacity_frames.max(1024) * 2;
        let rb = HeapRb::<f32>::new(cap_samples);
        let (prod, cons) = rb.split();
        let nominal_ratio = (input_rate.max(8000) as f64) / (output_rate.max(8000) as f64);
        let target_fill = (capacity_frames / 4).clamp(128, 1024);

        (
            AdaptiveInputProducer { prod },
            Self {
                cons,
                nominal_ratio,
                phase: 0.0,
                prev_l: 0.0,
                prev_r: 0.0,
                curr_l: 0.0,
                curr_r: 0.0,
                primed: false,
                target_fill_frames: target_fill,
            },
        )
    }

    /// Pull `frames` stereo samples resampled to the mixer's clock (RT-safe, zero alloc).
    #[inline]
    pub fn pull_stereo(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let frames = out_l.len().min(out_r.len());
        let avail_frames = self.cons.occupied_len() / 2;

        if !self.primed {
            if avail_frames < self.target_fill_frames / 2 {
                out_l[..frames].fill(0.0);
                out_r[..frames].fill(0.0);
                return;
            }
            if let (Some(l), Some(r)) = (self.cons.try_pop(), self.cons.try_pop()) {
                self.prev_l = l;
                self.prev_r = r;
                self.curr_l = l;
                self.curr_r = r;
                self.primed = true;
            }
        }

        // Gentle proportional drift correction (+/- 0.5% max) keeps fill level centered
        let fill_error = (avail_frames as f64) - (self.target_fill_frames as f64);
        let drift_adjust = (fill_error * 0.000_005).clamp(-0.005, 0.005);
        let step = (self.nominal_ratio * (1.0 + drift_adjust)).clamp(0.25, 4.0);

        for i in 0..frames {
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.prev_l = self.curr_l;
                self.prev_r = self.curr_r;
                if let (Some(l), Some(r)) = (self.cons.try_pop(), self.cons.try_pop()) {
                    self.curr_l = l;
                    self.curr_r = r;
                } else {
                    // Underrun: decay gently to zero rather than hard-clicking
                    self.curr_l *= 0.92;
                    self.curr_r *= 0.92;
                }
            }

            let frac = self.phase as f32;
            out_l[i] = self.prev_l + (self.curr_l - self.prev_l) * frac;
            out_r[i] = self.prev_r + (self.curr_r - self.prev_r) * frac;
            self.phase += step;
        }
    }
}
