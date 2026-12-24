use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::dsp::analysis::{SPECTRUM_BINS, SPECTRUM_FLOOR_DB};

/// Snapshot published at ~30 Hz by the non-real-time Windows WASAPI render loopback thread.
#[derive(Debug, Clone, Copy)]
pub struct LoopbackAnalysisSnapshot {
    pub master_lufs: f32,
    pub bins: [f32; SPECTRUM_BINS],
    pub peak_bin_db: f32,
}

impl Default for LoopbackAnalysisSnapshot {
    fn default() -> Self {
        Self {
            master_lufs: -96.0,
            bins: [SPECTRUM_FLOOR_DB; SPECTRUM_BINS],
            peak_bin_db: SPECTRUM_FLOOR_DB,
        }
    }
}

/// Spawns a passive, read-only Windows WASAPI Shared-Mode Render Loopback analyzer thread
/// (ITU-R BS.1770-4 Short-Term LUFS + 64-bin 20 Hz..20 kHz FFT spectrum).
/// Automatically sleeps at 0% CPU whenever `active` is `false` (e.g. minimized to tray or
/// when Native Virtual Speakers already feed the RT DSP tap directly).
#[cfg(windows)]
pub fn spawn_wasapi_loopback_analyzer(
    active: Arc<AtomicBool>,
) -> Arc<Mutex<LoopbackAnalysisSnapshot>> {
    use std::time::{Duration, Instant};

    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    use crate::dsp::analysis::{LufsMeter, SpectrumAnalyzer};

    let shared = Arc::new(Mutex::new(LoopbackAnalysisSnapshot::default()));
    let shared_worker = Arc::clone(&shared);

    std::thread::spawn(move || {
        unsafe {
            let _com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let mut spectrum = SpectrumAnalyzer::new(48_000.0);
            let mut lufs = LufsMeter::new(48_000.0);
            let mut mono_scratch: Vec<f32> = Vec::with_capacity(4096);

            loop {
                if !active.load(Ordering::Relaxed) {
                    if let Ok(mut guard) = shared_worker.lock() {
                        *guard = LoopbackAnalysisSnapshot::default();
                    }
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                }

                let Ok(enumerator) =
                    CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                else {
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                };

                let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                };

                let device_id = device
                    .GetId()
                    .ok()
                    .map(|pw| {
                        let s = pw.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(pw.0 as *const _));
                        s
                    })
                    .unwrap_or_default();

                let Ok(audio_client) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) else {
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                };

                let Ok(pwfx) = audio_client.GetMixFormat() else {
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                };

                let (sample_rate, channels, is_float, bits_per_sample) = {
                    let wfx = *pwfx;
                    let tag = wfx.wFormatTag;
                    let float_fmt = if tag == 3 {
                        true
                    } else if tag == 0xFFFE {
                        let ext = *(pwfx as *const WAVEFORMATEXTENSIBLE);
                        ext.SubFormat.data1 == 3
                    } else {
                        false
                    };
                    (
                        wfx.nSamplesPerSec.max(8_000),
                        (wfx.nChannels as usize).max(1),
                        float_fmt,
                        wfx.wBitsPerSample,
                    )
                };

                // 50 ms shared loopback buffer (500_000 x 100 ns units)
                let init_res = audio_client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    500_000,
                    0,
                    pwfx as *const WAVEFORMATEX,
                    None,
                );
                CoTaskMemFree(Some(pwfx as *const _));

                if init_res.is_err() {
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                }

                let Ok(capture) = audio_client.GetService::<IAudioCaptureClient>() else {
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                };

                if audio_client.Start().is_err() {
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                }

                spectrum.set_sample_rate(sample_rate as f32);
                lufs.set_sample_rate(sample_rate as f32);

                let mut last_dev_check = Instant::now();
                let mut last_publish = Instant::now();
                let mut last_audio_packet = Instant::now();
                let mut last_silence_tick = Instant::now();

                loop {
                    if !active.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(24));

                    let mut got_nonzero_frames = false;
                    let mut stream_dead = false;
                    mono_scratch.clear();

                    loop {
                        let Ok(pkt_frames) = capture.GetNextPacketSize() else {
                            stream_dead = true;
                            break;
                        };
                        if pkt_frames == 0 {
                            break;
                        }

                        let mut data_ptr: *mut u8 = std::ptr::null_mut();
                        let mut num_frames: u32 = 0;
                        let mut flags: u32 = 0;
                        if capture
                            .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                            .is_err()
                        {
                            stream_dead = true;
                            break;
                        }

                        let frames = num_frames as usize;
                        let is_silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0
                            || data_ptr.is_null();

                        if is_silent {
                            for _ in 0..frames {
                                lufs.push_stereo(0.0, 0.0);
                                mono_scratch.push(0.0);
                            }
                        } else if is_float && bits_per_sample == 32 {
                            let samples =
                                std::slice::from_raw_parts(data_ptr as *const f32, frames * channels);
                            for f in 0..frames {
                                let base = f * channels;
                                let l = samples[base];
                                let r = if channels > 1 { samples[base + 1] } else { l };
                                if l.abs() > 1e-6 || r.abs() > 1e-6 {
                                    got_nonzero_frames = true;
                                }
                                lufs.push_stereo(l, r);
                                mono_scratch.push(0.5 * (l + r));
                            }
                        } else if !is_float && bits_per_sample == 16 {
                            let samples =
                                std::slice::from_raw_parts(data_ptr as *const i16, frames * channels);
                            let inv = 1.0 / 32768.0_f32;
                            for f in 0..frames {
                                let base = f * channels;
                                let l = samples[base] as f32 * inv;
                                let r = if channels > 1 {
                                    samples[base + 1] as f32 * inv
                                } else {
                                    l
                                };
                                if l.abs() > 1e-6 || r.abs() > 1e-6 {
                                    got_nonzero_frames = true;
                                }
                                lufs.push_stereo(l, r);
                                mono_scratch.push(0.5 * (l + r));
                            }
                        }

                        let _ = capture.ReleaseBuffer(num_frames);
                    }

                    if stream_dead {
                        break;
                    }

                    if !mono_scratch.is_empty() {
                        spectrum.push_samples(&mono_scratch);
                        if got_nonzero_frames {
                            last_audio_packet = Instant::now();
                        }
                    }

                    // WASAPI loopback emits 0 packets when Windows audio engine is completely silent;
                    // decay spectrum and advance silent LUFS blocks so meters return cleanly to floor.
                    if last_audio_packet.elapsed() >= Duration::from_millis(120) {
                        spectrum.decay_step();
                        if last_silence_tick.elapsed() >= Duration::from_millis(100) {
                            last_silence_tick = Instant::now();
                            lufs.push_silence_block();
                        }
                    }

                    if last_publish.elapsed() >= Duration::from_millis(32) {
                        last_publish = Instant::now();
                        if let Ok(mut guard) = shared_worker.lock() {
                            guard.master_lufs = lufs.short_term_lufs();
                            guard.bins = spectrum.bins();
                            guard.peak_bin_db = spectrum.peak_bin_db();
                        }
                    }

                    // Re-attach cleanly if the user switched default playback devices (e.g., Alias <-> Monitor)
                    if last_dev_check.elapsed() >= Duration::from_millis(1500) {
                        last_dev_check = Instant::now();
                        if let Ok(cur_dev) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
                            let cur_id = cur_dev
                                .GetId()
                                .ok()
                                .map(|pw| {
                                    let s = pw.to_string().unwrap_or_default();
                                    CoTaskMemFree(Some(pw.0 as *const _));
                                    s
                                })
                                .unwrap_or_default();
                            if !cur_id.is_empty() && cur_id != device_id {
                                break;
                            }
                        }
                    }
                }

                let _ = audio_client.Stop();
            }
        }
    });

    shared
}

#[cfg(not(windows))]
pub fn spawn_wasapi_loopback_analyzer(
    _active: Arc<AtomicBool>,
) -> Arc<Mutex<LoopbackAnalysisSnapshot>> {
    Arc::new(Mutex::new(LoopbackAnalysisSnapshot::default()))
}
