# AudioMix — Low-Latency Desktop Digital Audio Mixer

A Sonar-style desktop digital audio mixer built with a **lock-free, zero-allocation Rust real-time audio engine** (`crates/audio-engine`) and a **Tauri v2 + React/TypeScript** hardware-style console UI (`src/`, `src-tauri/`).

## Contents

1. [Top Control Bar](#1-top-control-bar)
2. [Five Channel Strips (`GAME`, `CHAT`, `MEDIA`, `AUX`, `MIC`)](#2-five-channel-strips-game-chat-media-aux-mic)
3. [Master Bus & ChatMix](#3-master-bus--chatmix)
4. [Bottom DSP Rack (Per-Channel Processing Chain)](#4-bottom-dsp-rack-per-channel-processing-chain)
5. [`Apps & Devices` Modal](#5-apps--devices-modal)
6. [`Import GG` Modal (SteelSeries GG Sonar Importer)](#6-import-gg-modal-steelseries-gg-sonar-importer)
7. [System Tray, Persistence & Background Engine](#7-system-tray-persistence--background-engine)
8. [Real-Time Audio Architecture, Glitch-Free Hardening & Low-CPU Design](#8-real-time-audio-architecture-glitch-free-hardening--low-cpu-design)
9. [Running, Testing & Building](#9-running-testing--building)
10. [Quick Tips & Controls](#10-quick-tips--controls)

---

## 1. Top Control Bar

A streamlined, clutter-free studio header keeping everyday mixing controls front-and-center while moving setup and customization into the unified **AudioMix Control Center**:

- **Preset Switcher (`Prof 1 ▾`, `Save`, `⋯` Menu):**
  - Switch between built-in factory presets (`Studio Default`, `FPS Footsteps`, `Broadcast Voice`, `Late Night Mode`) and custom user presets saved in `%APPDATA%\AudioMix\presets\` (`_last_session.json` is automatically excluded from user preset listings).
  - Applying or importing a preset updates channel DSP, faders, and mutes while **preserving your custom app routes, selected audio devices, Native Virtual Speakers setup, Auto-Ducking rules, HUD shortcut, hidden apps, and preferences**.
  - Click **`⋯`** beside `Save` to **Export Preset (`.json`)**, **Import Preset (`.json`)**, or **Delete** the active custom preset.
- **Live Mode Toggles (`Streamer`, `Ducking`):**
  - **Streamer:** Toggles Dual-Mix Streamer Mode (splits every channel and the Master Bus into independent **Personal (`PERS`)** and **Stream (`STRM`)** mixes).
  - **Ducking:** Voice-priority toggle that smoothly attenuates `MEDIA` (and optionally `GAME`) whenever `CHAT` or `MIC` exceeds your configured threshold (pulses amber with live `-XdB` reduction while actively ducking).
- **Quick Actions (`A ↔ B`, `Mini`, `Settings`):**
  - **`A ↔ B` (1-Click Output Switcher):** Instantly toggles your physical listening output between two pinned devices (e.g. Headphones ↔ Monitor Speakers, configured in **Settings → Audio Devices**, or auto-seeded on first click).
  - **`Mini`:** Switches AudioMix into its compact, per-pixel transparent **Pinned HUD Widget** (`500 × 480` frosted-glass floating mixer with all 5 channels, active app pills, live VU meters, Master Volume, ChatMix, Output Switcher, Master LUFS, `20%–88%` background opacity slider, drag-anywhere header, Unpin to full-screen Game Bar HUD, and 1-click return to the full console).
  - **`Settings`:** Opens the unified 6-tab **AudioMix Control Center** (**App Routing**, **Audio Devices**, **Virtual Speakers**, **HUD & Ducking**, **Appearance**, and **System & Import**).
- **Live Telemetry Pill (`48.0kHz · DSP X.X% · XRUN 0`):**
  - Displays the engine sample rate, percentage of the real-time audio callback deadline consumed by DSP (~2.67 ms budget per 128-sample block at 48 kHz), and `XRUN` (buffer dropout counter). The status dot turns amber if stream health degrades or DSP load exceeds 50%.

---

## 2. Five Channel Strips (`GAME`, `CHAT`, `MEDIA`, `AUX`, `MIC`)

Click any strip to select it and edit its dedicated DSP chain in the bottom rack.

- **Per-Channel Device Selector & Link-All (`🔗`):**
  - **`GAME`, `CHAT`, `MEDIA`, `AUX`:** Select the physical playback endpoint for each channel. When **Linked (`🔗`)** is enabled, changing any playback channel updates all four playback channels and switches Windows' active default playback endpoint via typed `IPolicyConfig` (or switches AudioMix's physical monitor output in Native Virtual Speakers mode, with automatic `#1` / `#2` disambiguation for identical monitors and automatic filtering of `[V]` virtual speakers to prevent feedback loops). Unlink to target outputs independently.
  - **`MIC`:** Independent selector choosing your physical microphone (also sets the target for hardware mute & volume sync).
- **DSP Status Chips (`RNNOISE`, `GATE`, `EQ`, `DE-ESS`, `BASS`, `WIDE`, `COMP`, `LIM`):** Micro-indicators showing at a glance which DSP modules are active on that channel.
- **Adaptive Faders (`MIX` / `PERS` & `STRM`):**
  - Logarithmic/dB console taper from `-60 dB` to `+12 dB`, with `0.0 dB` unity detent at 75% and `-∞` hard mute at `0.0`.
  - Automatically switches between **classic vertical console faders** on full-height windows and **sleek horizontal faders + horizontal stereo VU meters** on compact windows (`<= 800px` height) so controls never crowd or overlap.
  - **Scroll wheel** over any fader to fine-tune; **double-click** to snap back to `0.0 dB`.
  - In Native Virtual Speakers mode, faders run directly inside AudioMix's RT Rust DSP engine (keeping Windows sessions at full-scale 100% for maximum dynamic range). In standard App-Mix mode, faders scale Windows per-app session volume (`ISimpleAudioVolume`). On `MIC`, the fader also syncs with your Windows hardware microphone level (`IAudioEndpointVolume`).
- **Live Low-CPU Stereo VU Meter:**
  - HTML5 `<canvas>` stereo peak/RMS meter with ballistic decay, peak-hold ticks, and clip LED (`~30 FPS` active with idle-silence repaint skipping; pauses to `0%` CPU when hidden in the tray).
  - Uses true post-DSP / post-fader RT peaks on active Native Virtual Speaker & Mic DSP channels, and merges with a visibility-gated Windows WASAPI stereo peak sampler (`IAudioMeterInformation::GetChannelsPeakValues`) in App-Mix mode (filtering out Windows WASAPI loopback mirror sessions such as Discord Echo Cancellation / screen-share loopback so channels never bleed into each other).
- **Stereo Pan Slider (`L — R`):**
  - Adjusts left/right balance live on routed Windows playback apps via `IChannelAudioVolume`. Supports **scroll wheel** nudging and **double-click** to re-center.
- **Mute, Solo & Mic Monitoring Controls:**
  - **Playback channels (`GAME`–`AUX`):** `MUTE` (or `P-MUTE` / `S-MUTE` in Streamer Mode) silences the channel; **`SOLO`** isolates one or more channels by temporarily muting all non-soloed playback channels.
  - **`MIC` channel:**
    - **`MIC` / `MUTED` (or `MIC MUTE`):** Two-way hardware mute control. Toggles Windows' `IAudioEndpointVolume` mute *and* directly toggles the physical red **"X"** LED + capsule mute on the **SteelSeries Alias** (`VID 0x1038 / PID 0x1B04`) over USB HID. Tapping the physical touch-mute button on the Alias updates Windows mute, AudioMix's UI, and the system tray icon immediately.
    - **`MON` (or `MON-M`):** Enables or disables real-time headphone self-monitoring of your processed mic signal (RNNoise, Gate, EQ, Compressor). Whenever `MON` and Streamer Mode are both off, AudioMix releases the WASAPI mic capture stream so Discord/OBS never contend with an idle handle.
- **Inline Drag-and-Drop `Apps` Tray:**
  - Displays every running Windows app routed to that channel (plus active capture apps like Discord under `MIC`).
  - Drag app pills between channels or click `×` to return an app to `Apps to be routed`.
  - **Discord Voice vs. Videos & Pings Split:** Automatically separates Discord's native voice engine (`Discord (Voice)` → `CHAT`) from Chromium's `audio.mojom.AudioService` (`Discord (Videos & Pings)` → `MEDIA`) via `NtQueryInformationProcess`, so embedded chat videos and UI chimes follow `MEDIA` and never trigger Voice Auto-Ducking.
  - **Windows System Sounds & Toast Notifications:** Exposed as `System Sounds` and routed to `AUX` by default (including Windows 11 cross-process toast notification audio sessions and `ShellExperienceHost.exe`) so OS chimes and desktop banner alerts follow `AUX` and Master Bus levels.
- **Optional `Gen:` Test Signal Dropdown:**
  - Hidden from channel headers by default unless a signal is active (toggle via **Apps & Devices → Test Gen: ON/OFF**). Generates `440Hz` sine, `Pink` noise, or `Chord` into a channel's DSP chain to audition EQ, Noise Gate, Compressor, and Limiter behavior.

---

## 3. Master Bus & ChatMix

- **ChatMix Crossfader (`GAME 0 dB ← 50/50 → 0 dB CHAT`):**
  - Smoothly attenuates `CHAT` (moving left) or `GAME` (moving right) without altering either channel's individual fader position.
  - Supports **scroll wheel** nudging and **double-click** to reset to `50/50`.
- **Master Bus Fader(s) (`PERSONAL`, plus `STREAM` in Streamer Mode), `VU-P` / `VU-S`, & Live `LUFS` Badge:**
  - Global volume control scaling all channels (including unassigned playback apps in `Apps to be routed`). Supports **scroll wheel** fine-tuning, **double-click** to reset to `0.0 dB`, and **two-way Windows System Volume sync** — rolling your **keyboard volume wheel / media `Vol+` / `Vol-` / `Mute` keys** or dragging the Windows taskbar volume slider directly adjusts AudioMix's Master Bus across all channels (`GAME`, `CHAT`, `MEDIA`, `AUX`) with zero double-attenuation (while preserving manual `+0.1..+12 dB` DSP boosts above unity), and dragging AudioMix's Master Bus mirrors back to the Windows taskbar slider. When Windows switches default playback devices, AudioMix automatically pushes its Master Bus level onto the newly active endpoint rather than letting an old endpoint volume overwrite your mix.
  - Live **ITU-R BS.1770-4 Short-Term LUFS (3s)** loudness readout right in the Master Bus header (color-coded around the `-14 LUFS` streaming/broadcast target), driven by both the RT DSP master bus and passive Windows WASAPI render loopback.
- **`P-MUTE` / `S-MUTE`:** Mutes the entire Personal Mix or Stream Mix bus.
- **`Apps to be routed` Tray:**
  - Lists running Windows playback apps not yet assigned to a channel.
  - Drag any pill onto `GAME`, `CHAT`, `MEDIA`, or `AUX` to route it, or click the **`EyeOff`** button on a pill to hide noisy background apps from the tray (restorable in **Apps & Devices**).

---

## 4. Bottom DSP Rack (Per-Channel Processing Chain)

Each channel processes audio in a fixed, deterministic order:

`Input Gain → AI RNNoise (Mic only) → Noise Gate → 10-Band Parametric EQ → De-Esser / Bass Boost / Stereo Width → Compressor → Brickwall Limiter → Pan → Dual-Bus Faders`

### Left Card — Input Stage, AI RNNoise & Noise Gate
- **Input Gain (`-24.0 dB` to `+24.0 dB`):** Pre-DSP gain stage (also wired into Windows per-app session gain on playback channels and hardware mic level on `MIC`). Scroll wheel nudges `±0.5 dB`; double-click resets to `0.0 dB`.
- **AI RNNoise (`MIC` only):** Real-time neural noise suppression (`nnnoiseless`) to remove keyboard clicks, fans, and ambient room noise, with a wet/dry **Suppression Mix (`0–100%`)** slider.
- **Mic Calibration Check & Live Mic LUFS (`MIC` only):** Displays live Short-Term **Mic LUFS** alongside a 5-second **`Run Mic Check (5s)`** calibration test that measures active speech peak, noise floor, loudness, and clipping — returning an instant **Optimal / Too Quiet / Too Hot / Clipping / Noisy Background** verdict with 1-click **Auto-Fix Input Gain** or **Enable AI RNNoise** actions.
- **Noise Gate (`OPEN` / `GATED` live indicator):** Attenuates the signal when input falls below **Threshold (`-72` to `-6 dB`)**, shaped by **Release (`20–500 ms`)** and **Attenuation Range (`-90` to `-6 dB`)**.

### Center Card — Interactive 10-Band Parametric EQ
- **Header Controls:**
  - **`ACTIVE / BYPASS`:** Toggles the entire 10-band EQ without losing band settings.
  - **`A / B` Compare:** Maintains two independent 10-band EQ snapshots per channel (first toggle compares your active EQ curve against a flat `0.0 dB` curve so you can immediately audition your edits).
  - **`Reset`:** Flattens all 10 bands back to `0.0 dB`.
  - **`RTA` (Real-Time FFT Spectrum Overlay):** Toggles a smooth 64-bin (`20 Hz – 20 kHz`) Hann-windowed FFT spectrum analyzer directly behind the 10-band EQ curve (`~24 FPS` active with idle-silence skipping, paused completely when hidden in the tray), driven by the lock-free RT DSP tap (for Native Virtual Speakers / Mic / virtual inputs / `Gen:`) and visibility-gated Windows WASAPI render loopback (in App-Mix mode).
  - **`● LIVE DSP` / `○ VOL ONLY` Status Pill:** Indicates whether real audio is currently flowing through that channel's live Rust EQ/DSP chain (clicking `○ VOL ONLY` opens **Apps & Devices → Native Virtual Speakers**).
- **Interactive Frequency-Response Canvas (`20 Hz – 20 kHz` logarithmic):**
  - Renders the combined magnitude response curve across all active biquad bands (`HPF`, `Low Shelf`, `Peak`, `High Shelf`, `LPF`).
  - **Drag** any band node horizontally for Frequency and vertically for Gain; **scroll wheel** over a node to adjust its **Q (bandwidth)**.
  - Click any band pill (`B1`–`B10`) along the bottom or toggle the band checkbox in the header to enable/disable individual bands.

### Right Card — Compressor & Brickwall Limiter
- **Soft-Knee Compressor:** Controls dynamic range with a live **Gain Reduction (`dB`)** bar and adjustable **Threshold (`-48` to `0 dB`)**, **Ratio (`1:1`–`12:1`)**, **Makeup Gain (`0`–`+18 dB`)**, **Attack (`1–60 ms`)**, and **Release (`20–500 ms`)**.
- **1.5 ms Lookahead Brickwall Limiter:** Zero-allocation fixed lookahead ring buffer with smooth 0.5 ms attack envelope and adjustable ceiling (`-12.0` to `0.0 dBFS`, default `-0.5 dBFS`) that glides EQ-boosted peaks (such as `+6 dB` bass curves) cleanly under the ceiling without harsh clipping fuzz.
- **Extra Real-Time DSP Enhancers:**
  - **`MIC` — Split-Band De-Esser (`6.5 kHz`):** Dynamically tames harsh "S/T" vocal sibilance (`0–100%`) without dulling the rest of your voice.
  - **`GAME` / `CHAT` / `MEDIA` / `AUX` — Tone & Space DSP:** Smooth `85 Hz` **Bass Boost** (`0.0` to `+12.0 dB`) and Mid/Side **Stereo Width** (`0%` Mono · `100%` Natural · `200%` Wide).

---

## 5. `Apps & Devices` Modal (AudioMix Control Center)

Organized into a clean **6-tab two-pane Control Center** (press **`Esc`** to close) with live status badges:

- **Tab 1 — `App Routing`:** Searchable list of running Windows audio apps (`IAudioSessionManager2`) with channel filter pills (`All`, `Unrouted`, `GAME`, `CHAT`, `MEDIA`, `AUX`, `MIC`, `Hidden`), live mini horizontal signal level bars, inline **Per-App Volume Trim (`0–100%`) & App Mute** controls (works in both Native Virtual Speakers and App-Mix modes; double-click slider to reset), segmented channel route buttons, and a Hidden Apps restore strip.
- **Tab 2 — `Audio Devices`:** Hero cards for **Personal Mix Output**, optional **Stream Mix Output (OBS / Capture)**, **1-Click Output Switcher (A ↔ B)** (pin Headphones + Speakers with instant Swap), **Playback Channel Outputs** (`Linked All` toggle — expands 4 independent channel overrides only when unlinked), **Microphone Input**, and a collapsible **Advanced External Channel Inputs** drawer (`Adaptive ASRC`).
- **Tab 3 — `Virtual Speakers` (AudioMix Native Virtual Speakers — Built-In 4-Channel Live DSP):** Spawns 4 **playback-only** virtual USB speakers directly inside AudioMix (`AudioMix - Game`, `AudioMix - Chat`, `AudioMix - Media`, `AudioMix - Aux`) over a pure-Rust USB/IP v0x0111 + UAC1 server using Microsoft's built-in `usbaudio.sys` and the official EV-signed `usbip-win2` kernel bus driver — displayed as 4 live channel status tiles with driver/admin readiness badges, 3-step onboarding (if needed), 1-click **Enable / Disable**, **Copy Boot Task**, and optional **External Virtual Cable Fallback**.
- **Tab 4 — `HUD & Ducking`:**
  - **Game Bar HUD Global Shortcut Keycap Grid:** Pick or disable your global Windows hotkey (`Ctrl+Alt+M`, `F9`, `Win+Alt+A`, `Alt+Shift+M`, `Ctrl+Shift+A`, `Ctrl+Alt+A`, `Disabled`, with automatic rollback if a shortcut is already reserved) to summon the per-pixel transparent Xbox Game Bar-style HUD overlay from any app or borderless game.
  - **In-Game Global Hotkeys (Zero-CPU Win32):** Assign optional global hotkeys for **Mic Mute Toggle**, **Master Mute Toggle**, **ChatMix → More Game (`-15%`)**, **ChatMix → More Chat (`+15%`)**, and **Output Switch (A ↔ B)**.
  - **Auto-Ducking (Voice Priority):** Toggle chips for voice triggers (`CHAT`, `MIC`) and duck targets (`MEDIA`, `GAME`) plus 2×2 sliders for **Voice Threshold**, **Duck Reduction (`-24` to `-3 dB`)**, **Ping Filter (`0–500 ms`)**, and **Hold / Release Tail**.
- **Tab 5 — `Appearance`:** 3-column visual swatch grid for all **18 curated console themes** (**Midnight Studio**, **Pitch Black OLED**, **Synthwave Neon**, **Vintage Analog**, **Broadcast Emerald**, **Crimson Tactical**, **Arctic Nord**, **Velvet Dracula**, **Sakura Dusk**, **Abyssal Deep**, **Matte Titanium**, **Phosphor Matrix**, **Tokyo Night**, **Solar Flare**, **Cobalt Pro**, **Moss & Copper**, **Mocha Pastel**, **Studio Light**) plus **Custom UI Accent & Per-Channel Color** tiles with 1-click Reset.
- **Tab 6 — `System & Import`:** **Boot on Windows Login** toggle (unified `AudioMixAutostart` Scheduled Task + Run registry), 1-click **SteelSeries GG Sonar Importer** launcher, **Full Settings Backup & Restore** (`.json` bundle), and **Channel Test Signal Generator (`Test Gen`)** toggle.
- **Tab 7 — `About & FAQ`:** Version badge, live **Check for Updates** + 1-click **Install** (backed by GitHub Actions CI in `.github/workflows/release.yml`), **GitHub Releases** link, and a collapsible 8-topic FAQ explaining how AudioMix's virtual speakers, app routing, per-app trim, HUD/hotkeys, output switcher, ducking, mic mute sync, and backups work.

---

## 6. `Import GG` Modal (SteelSeries GG Sonar Importer)

- **Read-Only SQLite Scanner:** Reads `C:\ProgramData\SteelSeries\GG\apps\sonar\db\database.db` (or a custom database path) strictly read-only without altering GG.
- **Active Setup Tab:** Previews Sonar's active mode, master level, devices, and all 5 channel profiles. Selectively import 10-band EQs/DSP/ClearCast AI, channel volumes/mutes, and hardware devices, with an option to save directly as an AudioMix preset.
- **Sonar Library Tab:** Browse, filter, and search 400+ built-in Sonar game/voice presets by channel (`GAME`, `CHAT`, `MEDIA`, `AUX`, `MIC`) and apply any single preset straight to that channel.

---

## 7. System Tray, Persistence & Background Engine

- **Minimize-to-Tray & Single-Instance Guard:** Closing the window keeps AudioMix running silently in the Windows system tray. Interactive relaunches (e.g., Desktop shortcut) signal a Win32 named event (`Local\AudioMixDesktopMixerShowWindow`) to restore and focus the running window, while secondary `--minimized` / `--background` startup triggers exit silently so they never steal focus from games or apps.
- **Right-Click System Tray Menu:**
  - **Open AudioMix** — Restores and focuses the console window.
  - **Mute / Unmute Microphone** — Toggles hardware mic mute + SteelSeries Alias LED. Whenever the mic is muted, the tray icon displays a high-contrast **crimson badge with a white mute slash** and updates the tooltip (`AudioMix — MIC MUTED`).
  - **Output Device ▸** — Submenu listing active physical Windows playback endpoints (`✓` on the active device) for instant switching without opening the app.
  - **Presets ▸** — Submenu listing all presets (`✓` on the active preset) with live UI sync.
  - **Quit AudioMix** — Saves session and window state, detaches Native Virtual Speakers cleanly, and restores your physical speaker as Windows' default playback device before exiting.
- **Automatic Persistence & Hot-Plug Sync:**
  - Debounced auto-save (800 ms) to `%APPDATA%\AudioMix\presets\_last_session.json`.
  - Window size and position saved to `%APPDATA%\AudioMix\window_state.json` (with off-screen monitor clamping on restore).
  - 3-second endpoint watcher auto-refreshes device dropdowns on USB hot-plug, auto-reconnects virtual speakers on boot, and mirrors external Windows taskbar default-device switches when `Link All` is enabled.

---

## 8. Real-Time Audio Architecture, Glitch-Free Hardening & Low-CPU Design

- **Zero-Allocation, Lock-Free Audio Callback:** `MixerGraph::process_block` / `process_block_routed` perform zero heap allocations and acquire zero blocking locks (verified by an automated `CountingAllocator` unit test; ~180–195 µs / 2666.7 µs budget at 48 kHz / 128 samples).
- **Windows 11 EcoQoS Opt-Out & Targeted MMCSS `"Pro Audio"`:** Opts the process out of Windows 11 Efficiency Mode & background timer throttling (`SetProcessInformation(ProcessPowerThrottling)`) while keeping normal process priority, and registers **only** the 5 real-time audio threads (WASAPI output callback + 4 USB/IP audio receivers) with Windows MMCSS `"Pro Audio"` (`AVRT_PRIORITY_CRITICAL`) plus a 30 ms jitter buffer so launching heavy games or browsers never glitches audio.
- **Bit-Exact 1:1 Pass-Through & 4-Point Catmull-Rom Cubic ASRC:** Matched 48 kHz USB/IP streams copy bit-for-bit (`step == 1.0`, `±512`-frame deadband) with zero FM pitch modulation or resampling artifacts, smoothly engaging 4-point Catmull-Rom cubic interpolation only when real clock drift or sample-rate mismatch occurs. USB/IP pacing uses Windows kernel high-resolution waitable timers (`CreateWaitableTimerExW`) with `0.0%` spin-wait CPU.
- **Visibility-Gated Low-CPU Runtime (~1.4% Total CPU in Tray):**
  - Emits `mixer://meters`, `mixer://spectrum`, and `mixer://sessions` **only** to currently visible windows (`"main"` or `"overlay"`), skips 1024-pt FFT and BS.1770-4 LUFS math while hidden, and adapts telemetry wakeups to 40 Hz (visible) / 20 Hz (hidden) while keeping Auto-Ducking and keyboard volume sync active.
  - Automatically pauses WASAPI loopback capture, COM render-endpoint meter polling, and all WebView2 `requestAnimationFrame` / `setInterval` loops when hidden (`document.hidden`), caps active VU/RTA repaints (`~30 FPS` / `~24 FPS`) with idle-silence skipping, and reuses a persistent cached COM `SystemMasterMonitor` handle (`IAudioEndpointVolume`) for near-zero background overhead.
- **Lock-Free SPSC Messaging (`ringbuf`), Zipper-Free Smoothing & Safety:** Decouples UI control updates (`UI → Audio`), 60 Hz meter frames (`Audio → UI`), and analysis taps from the RT thread; applies ~10 ms one-pole parameter smoothing, x86/x86_64 FTZ/DAZ denormal protection, and automatic virtual-device feedback loop blocking.

---

## 9. Running, Testing & Building

```powershell
# Run all 20 automated audio-engine unit tests (biquad EQ, dynamics, enhancers, ASRC bit-exact & cubic THD,
# UAC1/USB-IP ISO PCM delivery, MMCSS/EcoQoS, FFT & BS.1770-4 LUFS, Discord role split, loopback filter, RT zero-alloc)
cargo test -p audio-engine --release -- --nocapture

# Launch in development mode
npm.cmd run tauri dev

# Build standalone release executable (embeds dist into target\release\audiomix.exe)
npm.cmd run build
cargo build --release -p audiomix --features custom-protocol

# Build the all-in-one Windows Setup Installer (target\release\bundle\nsis\AudioMix_*_x64-setup.exe)
# Bundles WebView2 bootstrapper, official EV-signed usbip-win2 driver for all 4 live DSP channels
# (Game, Chat, Media, Aux), elevated AudioMixAutostart login task, and clean uninstaller.
.\scripts\build-installer.ps1
```

---

## 10. Quick Tips & Controls

- **Global Game Bar HUD Shortcut:** Press your configured hotkey (`Ctrl+Alt+M` default, or `F9` / custom in **Apps & Devices**) from any game or app to toggle the translucent overlay; press **`Esc`**, click outside, or press the hotkey again to dismiss, or click **Pin** to float it over your game.
- **Keyboard Volume Keys:** Your keyboard's **`Vol+` / `Vol-` / `Mute`** keys and volume wheel directly control AudioMix's **Master Bus** across all 4 playback channels (`GAME`, `CHAT`, `MEDIA`, `AUX`).
- **Scroll wheel** over any channel fader, master fader, pan slider, ChatMix crossfader, or Input Gain slider to fine-tune; **double-click** to snap back to unity (`0.0 dB` / center).
- **Drag any app pill** between `Apps to be routed` and `GAME`, `CHAT`, `MEDIA`, or `AUX` to route its live EQ/DSP, volume, Input Gain, Pan, Mute, Solo, and ChatMix immediately, or click the eye icon on an unassigned pill to hide background apps.
- Use **A / B** in the 10-band EQ header to compare your custom EQ curve against flat `0.0 dB` (or a second custom curve) in one click.
- Toggle **Test Gen: ON/OFF** inside **Apps & Devices** to reveal the per-channel `Gen:` dropdown (`440Hz`, `Pink`, `Chord`) for auditioning RNNoise, Noise Gate, EQ, and compression.
