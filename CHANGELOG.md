# Changelog

All notable changes to **AudioMix** are documented in this file.

## [Unreleased]

### Fixed
- **Windows 11 Cold-Boot System Tray Icon Race:** When launched via `--minimized` on Windows startup (`HKCU\...\Run`), re-asserts tray icon visibility and refreshes the tray menu/icon on the main thread after Explorer's taskbar settles (4 s and 14 s post-launch) so the AudioMix tray icon never goes missing on boot.
- **Automatic Boot Reconnect for Virtual Cables:** Updated the 2-second endpoint watcher in `src-tauri/src/lib.rs` so when Virtual Cables finish attaching a few seconds after Windows startup, AudioMix automatically rebuilds its 4 virtual input streams, restores the physical microphone as Windows default, and re-pins routed apps onto their virtual sinks without manual intervention.
- **Mic VU Bleed & Windows Default Microphone Hijack With Virtual Cables:** Updated `WindowsMeterSampler::sample()` to target the user's selected physical `MIC` capture endpoint (never metering a Virtual Cable capture endpoint even if Windows auto-selects a newly plugged Virtual Cable as default mic), added `set_system_default_capture_device()` to restore the physical microphone as Windows default on startup and when enabling Sonar Virtual DSP Mode, and sorted detected virtual cable pairs alphabetically (`Virtual Cable 01..04` → `GAME`/`CHAT`/`MEDIA`/`AUX`).
- **Modal Card Height Collapse in `Apps & Devices`:** Overrode `.modal-body > *` (`flex-shrink: 0`) and `.modal-body .dsp-module-card` (`height: auto; overflow: visible`) so the **Auto-Ducking** and **Full Settings Backup & Restore** cards render at full height and scroll cleanly instead of squishing at the bottom of the modal.
- **Windows 11 Toast Notification Sounds Grouped Under `System Sounds` (`AUX`):** Pre-syncs Windows 11's cross-process notification/alert audio session GUIDs (`{1E8A0100..0600-A28B-41C0-9BAF-328F7BEF863A}`) via `IAudioSessionManager::GetSimpleAudioVolume(&guid, 1)` and groups `ShellExperienceHost.exe` + `|#` system sessions under `System Sounds` so desktop toast banner chimes (like Antigravity / Action Center alerts) obey `AUX` volume & mute from millisecond zero, while freeing COM `PWSTR` allocations cleanly.
- **Duplicate-Monitor `cpal` Ordinal Selection:** `find_output_device()` now respects `#1`/`#2` suffixes when selecting the N-th matching `cpal` output device so `MON` and `Gen:` audio follow the exact selected monitor.
- **JSON Preset Import Parity:** `import_preset_json()` now preserves local device bindings (and existing `app_routes` if omitted), syncs hardware mic volume, and rebuilds audio capture if `Streamer Mode` or `MON` changes.
- **Alias Startup Mute Sync:** Aligns the physical SteelSeries Alias red-"X" LED with Windows `IAudioEndpointVolume` once on AudioMix launch so both start in sync even if the physical button was tapped while AudioMix was closed.
- **Single-Instance Relaunch Window Focus:** Relaunching AudioMix (e.g. via Desktop shortcut) while minimized to the system tray now signals a Win32 named event (`Local\AudioMixDesktopMixerShowWindow`) to restore and focus the running window instead of exiting silently.
- **Master Bus Scaling With `+12 dB` Channel Faders:** Clamped per-channel Windows session gain (`fader * input_gain`) to `0.0..=1.0` before applying `ChatMix` and `Master Bus`, ensuring Master smoothly attenuates boosted channels across 0–100%.
- **Preset Switching Preserves Custom App Routes & Syncs Mic State:** `apply_preset` now preserves user `app_routes`, syncs hardware mic volume, and rebuilds mic capture when `Streamer Mode` or `MON` changes.
- **Master Bus Control Over Unassigned Apps:** Unrouted playback apps in `Apps to be routed` now follow `Master Bus` volume and `P-MUTE` immediately upon launch.
- **Automatic Device & Taskbar Output Sync:** Polls Windows active render endpoints every 2 s to auto-refresh device dropdowns on USB hot-plug and mirror external Windows taskbar default-device switches when `Link All` is enabled.
- **Discord / WASAPI Loopback Mirror VU Isolation:** Filtered out Windows WASAPI Loopback mirror sessions (such as Discord's Echo Cancellation / screen-share loopback on `eRender`, whose `IAudioMeterInformation` reports `EP * vol * pan` whenever another app plays) so `CHAT` and `MEDIA` VU meters stay strictly independent when only media audio is playing.

### Changed
- **Comprehensive Feature Documentation (`README.md`):** Expanded `README.md` into a full section-by-section feature reference covering the Top Control Bar, Channel Strips, Master Bus & ChatMix, DSP Rack (RNNoise, Gate, 10-Band EQ + A/B Compare, Compressor, Limiter), `Apps & Devices` Modal, SteelSeries GG Importer, System Tray & Persistence, and Real-Time Audio Architecture.
- **Post-Fader / Post-Mute Windows Session VU Meters:** Scaled per-session `IAudioMeterInformation` peaks by each session's `ISimpleAudioVolume` (returning `0.0` when muted) so channel VU meters accurately reflect mute and fader attenuation.

### Added
- **Sonar Virtual DSP Mode (Automatic Virtual Audio Cable Routing for Live Per-Channel 10-Band EQ & Effects):**
  - Added `match_virtual_cable_pairs()` in `crates/audio-engine/src/policy_config.rs` (unit-tested against VB-Cable, Hi-Fi Cable, VoiceMeeter VAIO/AUX/VAIO3, VAC, and Virtual Cables `Speakers`/`Microphone` pairs) to automatically discover and pair installed virtual playback/capture cable endpoints.
  - Added 1-click **Sonar Virtual DSP Mode** (`set_virtual_dsp_mode`) supporting both **Single-Cable Shared Live DSP** (free VB-Cable) and **Multi-Channel Per-Channel Sonar Mode** (2–4 cables, auto-pinning dragged Windows apps to each channel's virtual sink without double-attenuating volumes), blocking feedback loops, keeping physical device switches seamless, and automatically restoring physical speakers as Windows default on disable or clean exit.
  - Added the **Sonar Virtual DSP Mode** setup card inside `Apps & Devices` and a clickable **`● LIVE DSP` / `○ VOL ONLY`** status pill in the 10-band EQ header (`DspPanel.tsx`).
- **Native Discord Process-Role Split (`Discord (Voice)` vs. `Discord (Videos & Pings)`) & Auto-Ducking Ping Filter:**
  - Added fast cached `NtQueryInformationProcess(ProcessCommandLineInformation = 60)` process-role detection in `crates/audio-engine/src/wasapi_sessions.rs` so Discord's native `discord_voice.node` engine exposes as **`Discord (Voice)`** (`CHAT`) while Chromium's `--utility-sub-type=audio.mojom.AudioService` exposes separately as **`Discord (Videos & Pings)`** (`MEDIA`) — migrating existing v3 sessions once (`PRESET_SCHEMA_VERSION = 4`) so chat videos and notification pings never falsely trigger Voice Auto-Ducking.
  - Added a configurable **Ping Filter (`min_trigger_ms`, default `150 ms`, range `0–500 ms`)** to Auto-Ducking (`DuckingConfig`, `lib.rs`, `AppRouterModal.tsx`) so brief notification/join/leave chimes don't duck music or games while sustained speech triggers cleanly.
- **Auto-Ducking (Voice Priority), Compact Floating Mini-Mode, Custom Color Picker, Full Settings Backup/Restore & Extra RT DSP Modules:**
  - **Auto-Ducking Toggle (`#4`):** Added a Top Bar `Ducking: ON/OFF` toggle (with live amber `Duck -XdB` indicator while active) and full rule controls in `Apps & Devices` (triggers: `CHAT`/`MIC`; targets: `MEDIA`/`GAME`; threshold, reduction dB, and hold/release ms), smoothly attenuating both Windows per-app sessions and the RT DSP graph.
  - **Compact Floating Mini-Mode (`#7`):** Added a `Mini` Top Bar toggle switching AudioMix into an always-on-top `476 × 162` floating control bar (`MiniConsole.tsx`) with Mic Mute LED, Master Mute, Ducking toggle, Output Switcher, Master Volume, ChatMix, Master LUFS, Pin toggle, and 1-click restore to saved full-console geometry.
  - **Custom Accent & Channel Color Picker (`#8`):** Extended the Theme Picker popover with live color pickers for the global UI Accent and each channel strip (`GAME`, `CHAT`, `MEDIA`, `AUX`, `MIC`), persisting to `localStorage` with 1-click Reset.
  - **Full Settings Backup & Restore (`#9`):** Added `export_full_backup` / `import_full_backup` bundling active session, all user presets, app routes, hidden apps, auto-ducking rules, window geometry, theme, and custom colors into a single portable `.json` file (gracefully preserving local hardware devices on migration).
  - **Extra RT DSP Enhancers (`#10`):** Implemented zero-allocation `ChannelEnhancer` (`crates/audio-engine/src/dsp/enhancer.rs`) adding a 6.5 kHz split-band **De-Esser** on `MIC` plus an 85 Hz **Bass Boost** (`0..+12 dB`) and Mid/Side **Stereo Width** (`0..200%`) on playback channels, verified with dedicated unit tests and zero-allocation RT safety checks.
- **Real-Time FFT Spectrum Analyzer (RTA) Behind the 10-Band EQ & Live ITU-R BS.1770-4 LUFS + Mic Check:**
  - Added pure-Rust zero-dependency 1024-point Hann-windowed radix-2 FFT (`SpectrumAnalyzer`, 64 log-spaced bins across `20 Hz – 20 kHz`) and 2-stage K-weighted Short-Term (3.0 s) `LufsMeter` in `crates/audio-engine/src/dsp/analysis.rs` (unit-tested for 440 Hz tone accuracy and BS.1770-4 1 kHz `-14 LUFS` calibration).
  - Added a passive, non-RT Windows WASAPI Shared-Mode Render Loopback analyzer (`crates/audio-engine/src/wasapi_loopback.rs`) with automatic default-device hot-switch reconnection plus a lock-free zero-allocation SPSC RT analysis tap in `MixerGraph`.
  - Added a toggleable **60 FPS RTA Spectrum Overlay** (`RTA` button) behind the 10-band EQ curve in `EqCanvas`, a color-coded **Master Short-Term LUFS** badge on the Master Bus, and a **Mic LUFS + 5-Second Mic Calibration Check** (with 1-click Auto-Fix Gain / Enable RNNoise suggestions) inside the `MIC` DSP panel.
- **6 Console Color Themes & Live Theme Switcher:**
  - Added 6 cohesive themes (**Midnight Studio**, **Pitch Black OLED**, **Synthwave Neon**, **Vintage Analog**, **Broadcast Emerald**, and **Studio Light**) via semantic CSS variables (`src/themes.ts`, `src/index.css`) with a Top Bar palette popover showing live preview swatches and `localStorage` persistence (applied before first paint).
  - Wired `EqCanvas` and `MeterCanvas` to read theme variables dynamically and repaint instantaneously via `MutationObserver` whenever the theme changes.
- **Smarter System Tray Menu & Dynamic Muted-Mic Tray Icon:**
  - Added **Output Device** and **Presets** submenus directly to the Windows system tray right-click menu with `✓` checkmarks for the active playback device and active preset, updating both Windows routing and the open UI (`mixer://preset-changed`) live.
  - Added a dynamic tray icon & tooltip indicator that composites a high-contrast crimson badge with a white mute slash onto the bottom-right corner of the tray icon whenever the microphone is muted (synced with UI toggles, tray toggles, Windows hardware mute, and SteelSeries Alias physical button taps).
- **Console UI Polish & Persistence:**
  - Added **mouse-wheel fine control** across all channel faders (`MIX`/`PERS`/`STRM`), Master Bus faders (`PERSONAL`/`STREAM`), Pan sliders, ChatMix crossfader, and Input Gain slider.
  - Added **EQ A/B Compare** (per-channel dual-slot toggle, comparing against a flat curve on first toggle) and one-click **Reset** (flatten to `0.0 dB`) buttons in the 10-band Parametric EQ header.
  - Added **Remember Window Size & Position** (`%APPDATA%\AudioMix\window_state.json`) across restarts, with off-screen monitor clamping.
  - Made the per-channel **`Gen:`** test signal dropdown hideable (hidden by default unless a test signal is active, toggleable via `Test Gen: ON/OFF` in `Apps & Devices`).
  - Added **Hide/Ignore Background Apps** (`hidden_apps`) with an inline hover `EyeOff` button on unassigned pills in `Apps to be routed` and one-click restore chips in `Apps & Devices`.
- **Two-Way SteelSeries Alias USB HID Hardware Mute & Red-"X" LED Sync (`alias_hid.rs`):**
  - Added direct USB HID control (`VID 0x1038`, `PID 0x1B04`, `UsagePage 0xFFC0`, 65-byte Output Report `[0x00, 0x23, 0x01/0x00, ...]`) wired into `set_hardware_mic_mute` so muting/unmuting in AudioMix (or from the tray menu) toggles both Windows `IAudioEndpointVolume` and the physical red "X" LED + hardware capsule mute on the SteelSeries Alias.
  - Added zero-CPU background HID event listener (`UsagePage 0xFFC1`, `[0x00, 0x23, 0x01/0x00, ...]`) with automatic USB hot-plug reconnect so tapping the physical mute touch-button on the SteelSeries Alias immediately updates Windows mute and AudioMix's `MIC` / `MUTED` UI state.
- **Windows System Sounds Routing (Defaults to `AUX`):**
  - Exposed Windows `System Sounds` (`IsSystemSoundsSession()` / `pid = 0`) as a routable playback app across all active render endpoints, with volume, mute, stereo pan, and live VU metering synced to its assigned channel.
  - Defaulted `System Sounds` to `AUX` in factory presets and migrated existing v2 sessions once (`PRESET_SCHEMA_VERSION = 3`) so Windows chimes/notifications are controlled by `AUX` + Master Bus instead of blasting at 100%.
- **Full Windows Control Wiring (`b5da31e`):**
  - Wired per-channel `Input Gain` into Windows per-app session volume (`ISimpleAudioVolume`) alongside Fader, Mute, Solo, ChatMix, and Master.
  - Wired per-channel stereo `Pan (L/R)` to Windows `IChannelAudioVolume` for live left/right balance on routed playback apps.
  - Wired `MIC` Fader and `MIC` Input Gain to Windows hardware microphone volume (`IAudioEndpointVolume::SetMasterVolumeLevelScalar`).
  - Added debounced auto-save (800 ms) and tray-quit persistence to `_last_session.json` for all fader, gain, pan, and DSP edits.
- **Live 60 FPS Windows Stereo VU Metering & Clean Mic Sharing:**
  - Added non-real-time 30 Hz `WindowsMeterSampler` (`IAudioMeterInformation::GetChannelsPeakValues`) with PID caching merged into the 60 Hz UI `MeterFrame` for routed apps, Mic, and Master Bus.
  - Kept `MIC` VU meter strictly post-DSP whenever `MON`, Streamer Mode, or Test Gen is active so RNNoise and Noise Gate attenuation are accurately visible.
  - Released the unused WASAPI `cpal` mic capture handle when `MON` and Streamer Mode are both off so Discord/OBS never contend with an idle capture stream.
- **Initial Full Console Release (`4b85247`):**
  - Lock-free zero-allocation Rust RT audio engine (`crates/audio-engine`) with 5 channels (`Game`, `Chat`, `Media`, `Aux`, `Mic`), 10-band Parametric EQ, RNNoise (`nnnoiseless`), Noise Gate, Compressor, Limiter, ChatMix, Dual-Mix / Streamer Mode, and adaptive ASRC.
  - Tauri v2 + React/TypeScript UI with pointer-based drag-and-drop `Apps` trays, deterministic session list sorting, and interactive 10-band EQ canvas.
  - Read-only SteelSeries GG (Sonar) preset importer and full Sonar preset library browser.
  - Per-channel audio device selectors with Link-All (`🔗`) mode, typed `#[windows_core::interface]` `IPolicyConfig` default-endpoint switching, and `#1`/`#2` disambiguation for duplicate monitor endpoints.
  - Hardware microphone mute sync (`IAudioEndpointVolume`), Windows system tray background mode, single-instance guard, and `Boot: ON/OFF` startup registration.
