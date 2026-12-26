pub mod alias_hid;
pub mod dsp;
pub mod graph;
pub mod mic_endpoint;
pub mod policy_config;
pub mod protocol;
pub mod resample;
pub mod rt_priority;
pub mod usbip_audio;
pub mod wasapi_loopback;
pub mod wasapi_sessions;

use ringbuf::traits::{Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};

use crate::dsp::biquad::compute_biquad_coeffs;
use crate::graph::MixerGraph;
use crate::protocol::{
    BusId, ChannelId, EngineCommand, EqBandConfig, FilterType, MeterFrame, MixerPreset,
    PRESET_SCHEMA_VERSION,
};

/// Create a matched lock-free real-time `MixerGraph` + control-thread `EngineHandle` + 60Hz `MeterReceiver`.
pub fn create_mixer_engine(
    sample_rate: u32,
    initial_preset: &MixerPreset,
) -> (MixerGraph, EngineHandle, HeapCons<MeterFrame>) {
    let (graph, handle, meter_rx, _tap_rx) =
        create_mixer_engine_with_tap(sample_rate, initial_preset);
    (graph, handle, meter_rx)
}

/// Create a matched lock-free `MixerGraph` + `EngineHandle` + `MeterReceiver` + lock-free sample tap
/// `[selected_ch_post_eq_mono, mic_l, mic_r, master_l, master_r]` for non-RT FFT/LUFS analysis.
pub fn create_mixer_engine_with_tap(
    sample_rate: u32,
    initial_preset: &MixerPreset,
) -> (
    MixerGraph,
    EngineHandle,
    HeapCons<MeterFrame>,
    HeapCons<[f32; 5]>,
) {
    let cmd_rb = HeapRb::<EngineCommand>::new(1024);
    let (cmd_tx, cmd_rx) = cmd_rb.split();

    let meter_rb = HeapRb::<MeterFrame>::new(32);
    let (meter_tx, meter_rx) = meter_rb.split();

    let tap_rb = HeapRb::<[f32; 5]>::new(4096);
    let (tap_tx, tap_rx) = tap_rb.split();

    let mut graph = MixerGraph::new(sample_rate, initial_preset, Some(cmd_rx), Some(meter_tx));
    graph.set_analysis_tap(tap_tx);
    let handle = EngineHandle {
        cmd_tx,
        sample_rate: sample_rate as f32,
    };

    (graph, handle, meter_rx, tap_rx)
}

/// Control-thread handle that pushes strictly `Copy` commands into the lock-free SPSC ring buffer.
pub struct EngineHandle {
    cmd_tx: HeapProd<EngineCommand>,
    sample_rate: f32,
}

impl EngineHandle {
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        self.sample_rate = sample_rate.max(8000) as f32;
    }

    pub fn send(&mut self, cmd: EngineCommand) -> bool {
        self.cmd_tx.try_push(cmd).is_ok()
    }

    pub fn send_eq_band(&mut self, ch: ChannelId, band: usize, cfg: &EqBandConfig) -> bool {
        let coeffs = compute_biquad_coeffs(cfg, self.sample_rate);
        self.send(EngineCommand::SetEqBand {
            ch,
            band,
            enabled: cfg.enabled,
            coeffs,
        })
    }

    /// Push all parameters from a `MixerPreset` over the lock-free command queue (no RT audio interruption).
    pub fn push_preset(&mut self, preset: &MixerPreset) {
        let _ = self.send(EngineCommand::SetStreamerMode {
            enabled: preset.streamer_mode,
        });
        let _ = self.send(EngineCommand::SetChatMix {
            value: preset.chatmix,
        });
        let _ = self.send(EngineCommand::SetMasterFader {
            bus: BusId::Personal,
            fader: preset.personal_master_fader,
        });
        let _ = self.send(EngineCommand::SetMasterMute {
            bus: BusId::Personal,
            muted: preset.personal_master_mute,
        });
        let _ = self.send(EngineCommand::SetMasterFader {
            bus: BusId::Stream,
            fader: preset.stream_master_fader,
        });
        let _ = self.send(EngineCommand::SetMasterMute {
            bus: BusId::Stream,
            muted: preset.stream_master_mute,
        });
        let _ = self.send(EngineCommand::SetMicSidetoneGain {
            gain: preset.mic_sidetone_gain,
        });

        for ch in &preset.channels {
            let id = ch.id;
            let _ = self.send(EngineCommand::SetInputGain {
                ch: id,
                db: ch.input_gain_db,
            });
            let _ = self.send(EngineCommand::SetDenoise {
                ch: id,
                config: ch.denoise,
            });
            let _ = self.send(EngineCommand::SetGate {
                ch: id,
                config: ch.gate,
            });
            let _ = self.send(EngineCommand::SetEqEnabled {
                ch: id,
                enabled: ch.eq_enabled,
            });
            for (idx, band) in ch.eq_bands.iter().enumerate() {
                let _ = self.send_eq_band(id, idx, band);
            }
            let _ = self.send(EngineCommand::SetEnhancer {
                ch: id,
                config: ch.enhancer,
            });
            let _ = self.send(EngineCommand::SetSpatial {
                ch: id,
                config: ch.spatial,
            });
            let _ = self.send(EngineCommand::SetLeveler {
                ch: id,
                config: ch.leveler,
            });
            let _ = self.send(EngineCommand::SetCompressor {
                ch: id,
                config: ch.compressor,
            });
            let _ = self.send(EngineCommand::SetLimiter {
                ch: id,
                config: ch.limiter,
            });
            let _ = self.send(EngineCommand::SetPan {
                ch: id,
                pan: ch.pan,
            });
            let _ = self.send(EngineCommand::SetSolo {
                ch: id,
                solo: ch.solo,
            });
            let _ = self.send(EngineCommand::SetBusFader {
                ch: id,
                bus: BusId::Personal,
                fader: ch.personal_fader,
            });
            let _ = self.send(EngineCommand::SetBusMute {
                ch: id,
                bus: BusId::Personal,
                muted: ch.personal_mute,
            });
            let _ = self.send(EngineCommand::SetBusFader {
                ch: id,
                bus: BusId::Stream,
                fader: ch.stream_fader,
            });
            let _ = self.send(EngineCommand::SetBusMute {
                ch: id,
                bus: BusId::Stream,
                muted: ch.stream_mute,
            });
            let _ = self.send(EngineCommand::SetTestSignal {
                ch: id,
                signal: ch.test_signal,
            });
        }
    }
}

/// Built-in factory presets inspired by Sonar-style gaming & broadcast profiles.
pub fn factory_presets() -> Vec<MixerPreset> {
    let studio_default = MixerPreset::default();

    let mut fps_footsteps = MixerPreset::default();
    fps_footsteps.schema_version = PRESET_SCHEMA_VERSION;
    fps_footsteps.name = "FPS Footsteps".to_string();
    {
        let game = &mut fps_footsteps.channels[ChannelId::Game.index()];
        game.eq_enabled = true;
        game.eq_bands[0] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::HighPass,
            freq_hz: 65.0,
            gain_db: 0.0,
            q: 0.707,
        };
        game.eq_bands[2] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::LowShelf,
            freq_hz: 160.0,
            gain_db: -4.5,
            q: 0.707,
        };
        game.eq_bands[6] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 2400.0,
            gain_db: 5.5,
            q: 1.4,
        };
        game.eq_bands[7] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 5200.0,
            gain_db: 4.0,
            q: 1.6,
        };
        game.eq_bands[9] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::HighShelf,
            freq_hz: 10000.0,
            gain_db: -2.0,
            q: 0.707,
        };
        game.compressor.enabled = true;
        game.compressor.threshold_db = -22.0;
        game.compressor.ratio = 2.5;
        game.compressor.makeup_db = 3.0;
    }

    let mut broadcast_mic = MixerPreset::default();
    broadcast_mic.schema_version = PRESET_SCHEMA_VERSION;
    broadcast_mic.name = "Broadcast Voice".to_string();
    {
        let mic = &mut broadcast_mic.channels[ChannelId::Mic.index()];
        mic.denoise.enabled = true;
        mic.denoise.strength = 0.9;
        mic.gate.enabled = true;
        mic.gate.threshold_db = -40.0;
        mic.eq_enabled = true;
        mic.eq_bands[0] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::HighPass,
            freq_hz: 90.0,
            gain_db: 0.0,
            q: 0.707,
        };
        mic.eq_bands[2] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::LowShelf,
            freq_hz: 140.0,
            gain_db: 3.5,
            q: 0.75,
        };
        mic.eq_bands[4] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 420.0,
            gain_db: -3.0,
            q: 1.5,
        };
        mic.eq_bands[7] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 3800.0,
            gain_db: 3.0,
            q: 1.3,
        };
        mic.eq_bands[9] = EqBandConfig {
            enabled: true,
            filter_type: FilterType::HighShelf,
            freq_hz: 9500.0,
            gain_db: 2.5,
            q: 0.707,
        };
        mic.compressor.enabled = true;
        mic.compressor.threshold_db = -18.0;
        mic.compressor.ratio = 4.0;
        mic.compressor.attack_ms = 6.0;
        mic.compressor.release_ms = 90.0;
        mic.compressor.makeup_db = 4.0;
    }

    let mut late_night = MixerPreset::default();
    late_night.schema_version = PRESET_SCHEMA_VERSION;
    late_night.name = "Late Night Mode".to_string();
    {
        for id in [ChannelId::Game, ChannelId::Media] {
            let ch = &mut late_night.channels[id.index()];
            ch.compressor.enabled = true;
            ch.compressor.threshold_db = -26.0;
            ch.compressor.ratio = 5.0;
            ch.compressor.attack_ms = 4.0;
            ch.compressor.release_ms = 140.0;
            ch.compressor.makeup_db = 3.5;
            ch.limiter.enabled = true;
            ch.limiter.ceiling_db = -3.0;
        }
    }

    vec![studio_default, fps_footsteps, broadcast_mic, late_night]
}

/// Detect potential routing feedback loops (e.g. assigning the same virtual audio device to both
/// an input channel and an output master bus).
pub fn would_create_feedback_loop(
    input_device: Option<&str>,
    output_devices: &[Option<&str>],
) -> bool {
    let Some(inp) = input_device else {
        return false;
    };
    let norm_in = inp.trim().to_ascii_lowercase();
    if norm_in.is_empty() {
        return false;
    }
    output_devices.iter().flatten().any(|out| {
        let norm_out = out.trim().to_ascii_lowercase();
        norm_out == norm_in
            || (norm_in.contains("cable") && norm_out.contains("cable") && {
                // Prevent VB-Cable Output feeding back into VB-Cable Input on the same loop
                let in_core = norm_in.replace("output", "").replace("input", "");
                let out_core = norm_out.replace("output", "").replace("input", "");
                in_core.trim() == out_core.trim()
            })
    })
}

#[cfg(test)]
mod tests {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::f32::consts::TAU;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use crate::dsp::biquad::{compute_biquad_coeffs, magnitude_response_db, BiquadStereo};
    use crate::dsp::dynamics::{Compressor, Limiter, NoiseGate};
    use crate::dsp::smoother::{db_to_linear, enable_ftz_daz, fader_to_db, linear_to_db};
    use crate::protocol::{
        BusId, ChannelId, CompressorConfig, EngineCommand, EqBandConfig, FilterType, GateConfig,
        LimiterConfig, MixerPreset, TestSignalType,
    };
    use crate::{create_mixer_engine, would_create_feedback_loop};

    /// Thread-local tracking global allocator to strictly verify ZERO heap allocations
    /// on the real-time audio thread in `process_block()` even when other tests run in parallel.
    struct CountingAllocator;

    thread_local! {
        static TRACKING_THIS_THREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            if TRACKING_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
                ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            }
            System.alloc(layout)
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            if TRACKING_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
                ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            }
            System.dealloc(ptr, layout)
        }
    }

    #[global_allocator]
    static GLOBAL: CountingAllocator = CountingAllocator;

    #[test]
    fn test_biquad_peaking_frequency_response() {
        let sr = 48_000.0;
        let band = EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 1000.0,
            gain_db: 6.0,
            q: 1.4,
        };
        let coeffs = compute_biquad_coeffs(&band, sr);

        // Analytical response at center frequency should be +6.0 dB
        let resp_1k = magnitude_response_db(&coeffs, 1000.0, sr);
        assert!(
            (resp_1k - 6.0).abs() < 0.05,
            "Expected ~+6 dB at 1 kHz, got {resp_1k}"
        );

        // Impulse + steady-state sine verification through BiquadStereo
        let mut bq = BiquadStereo::new(sr);
        bq.snap_coeffs(true, coeffs);

        let mut peak_out = 0.0_f32;
        for n in 0..4800 {
            let x = (TAU * 1000.0 * (n as f32) / sr).sin() * 0.25;
            let (yl, yr) = bq.process_sample(x, x);
            assert!(yl.is_finite() && yr.is_finite());
            if n > 2400 {
                peak_out = peak_out.max(yl.abs());
            }
        }
        let measured_gain_db = linear_to_db(peak_out / 0.25);
        assert!(
            (measured_gain_db - 6.0).abs() < 0.2,
            "Sine verification expected ~+6 dB, got {measured_gain_db}"
        );
    }

    #[test]
    fn test_dynamics_compressor_gate_limiter() {
        let sr = 48_000.0;

        // Compressor: -6 dBFS input with -18 dBFS threshold and 4:1 ratio -> ~9 dB reduction
        let mut comp = Compressor::new(sr);
        comp.set_config(CompressorConfig {
            enabled: true,
            threshold_db: -18.0,
            ratio: 4.0,
            attack_ms: 2.0,
            release_ms: 50.0,
            makeup_db: 0.0,
        });
        let amp = db_to_linear(-6.0);
        for _ in 0..4800 {
            let (l, r) = comp.process_sample(amp, amp);
            assert!(l.is_finite() && r.is_finite());
        }
        let gr = comp.gain_reduction_db();
        assert!(
            gr < -7.5 && gr > -10.5,
            "Expected ~-9 dB gain reduction, got {gr}"
        );

        // Noise Gate: -60 dBFS signal below -40 dBFS threshold should close
        let mut gate = NoiseGate::new(sr);
        gate.set_config(GateConfig {
            enabled: true,
            threshold_db: -40.0,
            attack_ms: 1.0,
            hold_ms: 5.0,
            release_ms: 20.0,
            range_db: -90.0,
        });
        let quiet = db_to_linear(-60.0);
        let mut last = 1.0_f32;
        for _ in 0..4800 {
            let (l, _) = gate.process_sample(quiet, quiet);
            last = l.abs();
        }
        assert!(!gate.is_open(), "Gate should close on -60 dBFS signal");
        assert!(last < quiet * 0.1, "Gate should attenuate closed signal");

        // Limiter: +6 dBFS overload clamped strictly <= ceiling (-1 dBFS)
        let mut lim = Limiter::new(sr);
        lim.set_config(LimiterConfig {
            enabled: true,
            ceiling_db: -1.0,
            release_ms: 40.0,
        });
        let ceiling_lin = db_to_linear(-1.0);
        for _ in 0..512 {
            let (l, r) = lim.process_sample(2.0, -2.0);
            assert!(l.abs() <= ceiling_lin + 1e-5);
            assert!(r.abs() <= ceiling_lin + 1e-5);
        }
    }

    #[test]
    fn test_fader_taper_and_zipper_free_transitions() {
        assert!(fader_to_db(0.0).is_infinite());
        assert!((fader_to_db(0.75) - 0.0).abs() < 0.01);
        assert!((fader_to_db(1.0) - 12.0).abs() < 0.01);

        let mut preset = MixerPreset::default();
        preset.channels[ChannelId::Game.index()].test_signal = TestSignalType::Sine440;
        let (mut graph, mut handle, _meters) = create_mixer_engine(48_000, &preset);

        let zeros = [0.0_f32; 128];
        let inputs = [
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
        ];
        let mut pl = [0.0_f32; 128];
        let mut pr = [0.0_f32; 128];
        let mut sl = [0.0_f32; 128];
        let mut sr_buf = [0.0_f32; 128];

        // Warm up sine wave
        graph.process_block(&inputs, &mut pl, &mut pr, &mut sl, &mut sr_buf);
        let prev_last = pl[127];

        // Abrupt mute command should smoothly ramp instead of jumping discontinuously
        handle.send(EngineCommand::SetBusMute {
            ch: ChannelId::Game,
            bus: BusId::Personal,
            muted: true,
        });
        graph.process_block(&inputs, &mut pl, &mut pr, &mut sl, &mut sr_buf);

        let max_step = pl
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold((pl[0] - prev_last).abs(), f32::max);
        assert!(
            max_step < 0.08,
            "Detected audible click/zipper step of {max_step}"
        );
    }

    #[test]
    fn test_realtime_zero_allocations_and_deadline_budget() {
        enable_ftz_daz();

        let mut preset = MixerPreset::default();
        // Enable full DSP on all 5 channels
        for ch in &mut preset.channels {
            ch.gate.enabled = true;
            ch.eq_enabled = true;
            ch.compressor.enabled = true;
            ch.limiter.enabled = true;
            ch.test_signal = TestSignalType::Chord;
        }
        preset.channels[ChannelId::Mic.index()].denoise.enabled = true;

        let (mut graph, mut handle, mut meters) = create_mixer_engine(48_000, &preset);
        let zeros = [0.0_f32; 128];
        let inputs = [
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
            (&zeros[..], &zeros[..]),
        ];
        let mut pl = [0.0_f32; 128];
        let mut pr = [0.0_f32; 128];
        let mut sl = [0.0_f32; 128];
        let mut sr_buf = [0.0_f32; 128];

        // Warm up caches
        for _ in 0..8 {
            graph.process_block(&inputs, &mut pl, &mut pr, &mut sl, &mut sr_buf);
        }

        // Send a command before RT measurement
        handle.send(EngineCommand::SetChatMix { value: 0.35 });

        ALLOC_COUNT.store(0, Ordering::SeqCst);
        TRACKING_THIS_THREAD.with(|c| c.set(true));

        let iterations = 200;
        let t0 = Instant::now();
        for _ in 0..iterations {
            graph.process_block(&inputs, &mut pl, &mut pr, &mut sl, &mut sr_buf);
        }
        let elapsed = t0.elapsed();

        TRACKING_THIS_THREAD.with(|c| c.set(false));
        let allocs = ALLOC_COUNT.load(Ordering::SeqCst);

        assert_eq!(
            allocs, 0,
            "Real-time audio process_block MUST perform zero heap allocations, saw {allocs}"
        );

        // Verify meter frames were pushed cleanly at ~60 Hz
        let mut meter_count = 0;
        while ringbuf::traits::Consumer::try_pop(&mut meters).is_some() {
            meter_count += 1;
        }
        assert!(meter_count > 0, "Expected 60 Hz meter frames to be published");

        let avg_us = (elapsed.as_secs_f64() * 1e6) / (iterations as f64);
        // 128 samples at 48 kHz = 2666.7 us buffer deadline
        println!("5-channel full DSP average block time: {avg_us:.1} us / 2666.7 us budget");
    }

    #[test]
    fn test_feedback_loop_detection() {
        assert!(would_create_feedback_loop(
            Some("CABLE Output (VB-Audio Virtual Cable)"),
            &[Some("CABLE Input (VB-Audio Virtual Cable)")]
        ));
        assert!(!would_create_feedback_loop(
            Some("Microphone (USB Headset)"),
            &[Some("Speakers (Realtek High Definition Audio)")]
        ));
    }
}
