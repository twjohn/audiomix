use std::f32::consts::{PI, TAU};

use crate::protocol::ChimeKind;

/// Zero-allocation, zero-file real-time chime synthesizer for subtle mute/switch/profile cues.
/// Mixed directly into Personal Master output only (never into Stream Mix).
#[derive(Debug, Clone)]
pub struct ChimeSynth {
    sample_rate: f32,
    active: bool,
    volume: f32,
    phase: f32,
    note_idx: usize,
    note_count: usize,
    note_pos: u32,
    note_len: u32,
    note_freqs: [f32; 2],
}

impl ChimeSynth {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: sample_rate.max(8000.0),
            active: false,
            volume: 0.3,
            phase: 0.0,
            note_idx: 0,
            note_count: 0,
            note_pos: 0,
            note_len: 1,
            note_freqs: [440.0, 440.0],
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
    }

    #[inline]
    pub fn trigger(&mut self, kind: ChimeKind, volume: f32) {
        let vol = volume.clamp(0.0, 1.0);
        if vol <= 0.001 {
            return;
        }
        self.volume = vol * 0.22; // Keep cues tasteful and never startling
        self.phase = 0.0;
        self.note_idx = 0;
        self.note_pos = 0;

        let (freqs, count, ms_per_note) = match kind {
            // Descending warm two-tone blip for Mute ON
            ChimeKind::MuteOn => ([587.33, 415.30], 2, 56.0),
            // Ascending crisp two-tone blip for Mute OFF / Live
            ChimeKind::MuteOff => ([440.0, 659.25], 2, 56.0),
            // Clean fifth interval for Output A <-> B Switch
            ChimeKind::Switch => ([523.25, 698.46], 2, 62.0),
            // Bright airy chime for Profile load
            ChimeKind::Profile => ([523.25, 783.99], 2, 72.0),
            // Ultra-short soft pip for ChatMix / subtle feedback
            ChimeKind::Tick => ([622.25, 622.25], 1, 42.0),
        };

        self.note_freqs = freqs;
        self.note_count = count;
        self.note_len = ((ms_per_note * 0.001) * self.sample_rate).round().max(64.0) as u32;
        self.active = true;
    }

    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        if !self.active {
            return 0.0;
        }

        let freq = self.note_freqs[self.note_idx];
        let t = (self.note_pos as f32) / (self.note_len as f32);
        // Smooth raised-cosine (Hann) envelope eliminates start/end clicks
        let env = 0.5 * (1.0 - (TAU * t).cos()) * (1.0 - 0.25 * t);
        // Fundamental + gentle 2nd harmonic for pleasant bell warmth
        let fundamental = (self.phase * TAU).sin();
        let harmonic = (self.phase * TAU * 2.0 + PI * 0.15).sin() * 0.16;
        let sample = (fundamental + harmonic) * env * self.volume;

        self.phase += freq / self.sample_rate;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }

        self.note_pos += 1;
        if self.note_pos >= self.note_len {
            self.note_pos = 0;
            self.note_idx += 1;
            if self.note_idx >= self.note_count {
                self.active = false;
            }
        }
        sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chime_synth_generates_bounded_finite_audio_and_decays_to_silence() {
        let mut synth = ChimeSynth::new(48_000.0);
        for kind in [
            ChimeKind::MuteOn,
            ChimeKind::MuteOff,
            ChimeKind::Switch,
            ChimeKind::Profile,
            ChimeKind::Tick,
        ] {
            synth.trigger(kind, 0.8);
            let mut max_abs = 0.0_f32;
            for _ in 0..12_000 {
                let s = synth.next_sample();
                assert!(s.is_finite());
                max_abs = max_abs.max(s.abs());
            }
            assert!(
                max_abs > 0.05 && max_abs <= 0.35,
                "Unexpected chime peak {max_abs} for {kind:?}"
            );
            assert_eq!(synth.next_sample(), 0.0, "Chime {kind:?} should finish within 250ms");
        }
    }
}
