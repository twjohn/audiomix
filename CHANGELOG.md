# Changelog

All notable changes to **AudioMix** are documented in this file.

## [Unreleased]

### Fixed
- **Discord / WASAPI Loopback Mirror VU Isolation:** Filtered out Windows WASAPI Loopback mirror sessions (such as Discord's Echo Cancellation / screen-share loopback on `eRender`, whose `IAudioMeterInformation` reports `EP * vol * pan` whenever another app plays) so `CHAT` and `MEDIA` VU meters stay strictly independent when only media audio is playing.

### Changed
- **Post-Fader / Post-Mute Windows Session VU Meters:** Scaled per-session `IAudioMeterInformation` peaks by each session's `ISimpleAudioVolume` (returning `0.0` when muted) so channel VU meters accurately reflect mute and fader attenuation.

### Added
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
