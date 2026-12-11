# AudioMix — Low-Latency Desktop Digital Audio Mixer

A Sonar-style desktop digital audio mixer built with a **lock-free, zero-allocation Rust real-time audio engine** (`crates/audio-engine`) and a **Tauri v2 + React/TypeScript** hardware-style console UI (`src/`, `src-tauri/`).

## Features

- **5-Channel Mixing Console:** `Game`, `Chat`, `Media`, `Aux`, and `Mic` strips routed into a Master Bus with logarithmic/dB console faders (`-60 dB` to `+12 dB`, `0.0` hard mute, `0 dB` unity detent at 75%).
- **Dual-Mix / Streamer Mode:** Independent **Personal Mix** (headphones) and **Stream Mix** (OBS / virtual capture device) faders, mutes, and master output endpoints.
- **ChatMix Crossfader:** Smoothly attenuates `Game` vs. `Chat` without moving individual channel faders.
- **Deterministic Per-Channel DSP Chain:**
  `Input Gain → RNNoise AI Noise Suppression (Mic) → Noise Gate → 5-Band Parametric EQ → Soft-Knee Compressor → Brickwall Limiter → Pan → Dual-Bus Faders`
- **Real-Time Safety:**
  - Zero heap allocations and zero blocking locks inside `MixerGraph::process_block` (verified by automated `CountingAllocator` unit test).
  - Lock-free SPSC ring buffers (`ringbuf`) for UI→Audio commands and 60 Hz Audio→UI meter frames.
  - Sample-by-sample one-pole parameter smoothing (~10 ms) to eliminate zipper noise.
  - CPU FTZ/DAZ denormal flushing on x86/x86_64 audio threads.
- **Windows WASAPI Integration:**
  - WASAPI Shared Mode output & input streams via `cpal` with automatic adaptive sample-rate conversion (`AdaptiveInputConsumer`) for clock/rate mismatches (e.g., 44.1 kHz mic → 48 kHz headset) and hot-plug recovery.
  - Per-app session discovery & routing via Windows `IAudioSessionManager2`.
  - Explicit audio feedback-loop prevention when assigning virtual cables.
- **60 FPS Hardware Metering & Interactive EQ:**
  - HTML5 `<canvas>` stereo VU/RMS + peak-hold meters driven by `requestAnimationFrame` with zero React re-renders per tick.
  - Interactive 20 Hz–20 kHz logarithmic Parametric EQ curve with draggable nodes (drag for freq/gain, scroll wheel for Q).
- **Versioned JSON Presets:** Built-in factory profiles (`Studio Default`, `FPS Footsteps`, `Broadcast Voice`, `Late Night Mode`) plus Save, Delete, Export, and Import JSON.

## Running & Building

```powershell
# Run DSP math, dynamics, zipper-free, and zero-allocation RT-safety tests
cargo test -p audio-engine --release -- --nocapture

# Launch in development mode
npm.cmd run tauri dev

# Build standalone release executable (embeds dist into audiomix.exe)
npm.cmd run build
cargo build --release -p audiomix --features custom-protocol
```

## Quick Tips

- **Double-click** any channel fader, master fader, pan slider, input gain, or ChatMix slider to snap back to unity (`0.0 dB` / center).
- Use the **Test Gen** dropdown at the bottom of any channel strip (`440 Hz Sine`, `Pink Noise`, `Warm Chord`) to audition EQ, compression, gating, limiting, and ChatMix immediately.
- Click **Apps & Devices** in the top bar to assign running Windows apps (Discord, Spotify, games, browsers) to `Game`, `Chat`, `Media`, or `Aux`, or bind virtual audio cables (such as VB-Cable) to separate Personal and Stream buses.
