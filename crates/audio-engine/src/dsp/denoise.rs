use nnnoiseless::{DenoiseState, FRAME_SIZE};

use crate::protocol::DenoiseConfig;

/// Real-time safe RNNoise wrapper (`nnnoiseless`) for Microphone noise suppression.
/// All buffers and RNNoise neural network state are pre-allocated once during initialization;
/// `process_sample` performs ZERO heap allocations.
pub struct MicDenoiser {
    config: DenoiseConfig,
    state: Box<DenoiseState<'static>>,
    in_buf: [f32; FRAME_SIZE],
    out_buf: [f32; FRAME_SIZE],
    dry_buf: [f32; FRAME_SIZE],
    pos: usize,
}

impl MicDenoiser {
    pub fn new() -> Self {
        Self {
            config: DenoiseConfig::default(),
            state: DenoiseState::new(),
            in_buf: [0.0; FRAME_SIZE],
            out_buf: [0.0; FRAME_SIZE],
            dry_buf: [0.0; FRAME_SIZE],
            pos: 0,
        }
    }

    pub fn set_config(&mut self, config: DenoiseConfig) {
        self.config = config;
    }

    /// Process a stereo sample pair (Mic is treated as mono sum for RNNoise, output blended wet/dry).
    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.config.enabled {
            return (l, r);
        }

        let mono = 0.5 * (l + r);
        // RNNoise expects PCM scale [-32768.0, 32767.0]
        self.in_buf[self.pos] = mono * 32767.0;
        let dry_delayed = self.dry_buf[self.pos];
        self.dry_buf[self.pos] = mono;

        let wet = self.out_buf[self.pos] * (1.0 / 32767.0);
        self.pos += 1;

        if self.pos >= FRAME_SIZE {
            self.state.process_frame(&mut self.out_buf, &self.in_buf);
            self.pos = 0;
        }

        let strength = self.config.strength.clamp(0.0, 1.0);
        let blended = dry_delayed * (1.0 - strength) + wet * strength;
        (blended, blended)
    }
}

impl Default for MicDenoiser {
    fn default() -> Self {
        Self::new()
    }
}
