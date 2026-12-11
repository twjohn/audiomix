# AudioMix — Low-Latency Desktop Digital Audio Mixer

A Sonar-style desktop digital audio mixer built with a **lock-free, zero-allocation Rust real-time audio engine** (`crates/audio-engine`) and a **Tauri v2 + React/TypeScript** hardware-style console UI (`src/`, `src-tauri/`).

## Features

- **5-Channel Mixing Console:** `Game`, `Chat`, `Media`, `Aux`, and `Mic` strips routed into a Master Bus with logarithmic/dB console faders (`-60 dB` to `+12 dB`, `0.0` hard mute, `0 dB` unity detent at 75%).
- **Dual-Mix / Streamer Mode:** Independent **Personal Mix** (headphones) and **Stream Mix** (OBS / virtual capture device) faders, mutes, and master output endpoints.
- **ChatMix Crossfader:** Smoothly attenuates `Game` vs. `Chat` without moving individual channel faders.
- **Deterministic Per-Channel DSP Chain:**
  `Input Gain → RNNoise AI Noise Suppression (Mic) → Noise Gate → 10-Band Parametric EQ → Soft-Knee Compressor → Brickwall Limiter → Pan → Dual-Bus Faders`
- **Real-Time Safety:**
  - Zero heap allocations and zero blocking locks inside `MixerGraph::process_block` / `process_block_routed` (verified by automated `CountingAllocator` unit test; ~180–195 µs / 2666.7 µs budget @ 48 kHz / 128 samples).
  - Lock-free SPSC ring buffers (`ringbuf`) for UI→Audio commands and 60 Hz Audio→UI meter frames.
  - Sample-by-sample one-pole parameter smoothing (~10 ms) to eliminate zipper noise.
  - CPU FTZ/DAZ denormal flushing on x86/x86_64 audio threads.
- **Windows WASAPI Integration:**
  - **Drag-and-Drop App Routing:** Sonar-style inline `Apps` trays on every channel strip (`Game`, `Chat`, `Media`, `Aux`, `Mic`) plus `Apps to be routed` under `Master Bus` and the `Apps & Devices` modal (`IAudioSessionManager2`), including Windows **System Sounds** routed to `Aux` by default.
  - **Full Live Control Sync:** Per-channel Fader, Input Gain, Mute, Solo, ChatMix, Master, and Stereo Pan (`ISimpleAudioVolume` + `IChannelAudioVolume`) sync directly onto routed Windows playback apps.
  - **Per-Channel Output Devices & Link-All (`🔗`):** Switch Windows' active default playback endpoint via typed `IPolicyConfig` (with automatic `#1` / `#2` disambiguation for identical monitors), or unlink channels for independent routing.
  - **Hardware Microphone Control:** Direct two-way mute & volume sync with your physical Windows microphone (`IAudioEndpointVolume`) plus USB HID red-"X" LED & hardware mute sync for the **SteelSeries Alias** (`VID 0x1038 / PID 0x1B04`), releasing the WASAPI capture handle automatically when `MON` and Streamer Mode are off.
  - **Adaptive ASRC & Feedback Prevention:** Shared Mode streams via `cpal` with adaptive sample-rate conversion (`AdaptiveInputConsumer`), hot-plug recovery, and audio feedback-loop blocking.
- **60 FPS Live Metering & Interactive 10-Band EQ:**
  - HTML5 `<canvas>` stereo VU/RMS + peak-hold meters combining real-time DSP meters with a 30 Hz non-RT Windows WASAPI stereo peak sampler (`IAudioMeterInformation::GetChannelsPeakValues`) so routed apps, Master Bus, and Mic stay live at 60 FPS.
  - Interactive 20 Hz–20 kHz logarithmic 10-band Parametric EQ curve with draggable nodes (drag for freq/gain, scroll wheel for Q), per-channel **A/B Compare**, and one-click **Reset** to flat `0.0 dB`.
- **SteelSeries GG (Sonar) Importer & Library Browser:** Read-only SQLite import of your active Sonar channels, 10-band EQs, Noise Gate, Compressor, ClearCast/RNNoise settings, and 400+ Sonar game/voice presets from `C:\ProgramData\SteelSeries\GG\apps\sonar\db\database.db`.
- **Smarter System Tray, Window Persistence & Windows Startup:** Minimizes to the Windows system tray on close with right-click **Output Device** and **Presets** submenus, a live red muted-mic tray icon badge, remembered window size & position (`window_state.json`), single-instance relaunch restore, `--minimized` launch on Windows boot (`Boot: ON/OFF`), and auto-saved `_last_session.json`.
- **Versioned JSON Presets:** Built-in factory profiles (`Studio Default`, `FPS Footsteps`, `Broadcast Voice`, `Late Night Mode`) plus Save, Delete, Export, and Import JSON.

## Running & Building

```powershell
# Run DSP math, dynamics, zipper-free, device endpoint, and zero-allocation RT-safety tests
cargo test -p audio-engine --release -- --nocapture

# Launch in development mode
npm.cmd run tauri dev

# Build standalone release executable (embeds dist into target\release\audiomix.exe)
npm.cmd run build
cargo build --release -p audiomix --features custom-protocol
```

## Quick Tips

- **Scroll wheel** over any channel fader, master fader, pan slider, ChatMix slider, or Input Gain slider to nudge values precisely; **double-click** to snap back to unity (`0.0 dB` / center).
- **Drag any app pill** between `Apps to be routed` and `GAME`, `CHAT`, `MEDIA`, or `AUX` trays to route its live volume, Input Gain, Pan, Mute, Solo, and ChatMix immediately, or click the eye icon on an unassigned app pill to hide background apps (restorable inside **Apps & Devices**).
- Toggle **Test Gen: ON/OFF** inside **Apps & Devices** to show the per-channel `Gen:` test signal dropdown (`440Hz`, `Pink`, `Chord`) for auditioning RNNoise, Noise Gate, 10-band EQ, and compression.
