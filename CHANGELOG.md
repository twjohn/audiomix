# Changelog

All notable changes to **AudioMix** are documented in this file.

## [Unreleased]

## [1.6.4] - 2027-01-01

### Fixed
- **SteelSeries Alias Standalone Hardware Mute Detection (`alias_hid.rs`):** Discovered that the SteelSeries Alias firmware suppresses unsolicited `0xFFC1` button-press HID interrupts after a cold boot when SteelSeries GG is not running, while its `0xFFC0` status query opcode (`0x20`, `reply[2] = 0|1`) always returns the live hardware capsule & red-"X" LED state standalone. Combined the overlapped `0xFFC1` listener with a serialized 150 ms `CMD 0x20` status poll (`HID_CMD_LOCK` + `LAST_KNOWN_ALIAS_MUTED` dedupe) so physical mute button presses always sync to AudioMix and Windows with zero SteelSeries GG dependency.

## [1.6.3] - 2027-01-01

### Fixed
- **SteelSeries Alias Physical Mute Button Reliability (`alias_hid.rs`, `lib.rs`):** Switched the Alias `0xFFC1` HID event listener from blocking synchronous `ReadFile` to `FILE_FLAG_OVERLAPPED` with 2-second kernel waits and live `HidD_GetAttributes` health checks so USB selective suspend / sleep-wake can never leave the listener stuck on a dead handle. Also shared `last_synced_mic_muted` across all mute paths so the 350 ms Windows poller never writes redundant HID commands back to the Alias right after a physical tap, and narrowed/consumed self-echo suppression (`200 ms`).

## [1.6.2] - 2026-12-29

### Added
- **Custom Themed Frameless Titlebar (`tauri.conf.json`, `lib.rs`, `TopBar.tsx`, `tauriBridge.ts`, `index.css`):** Replaced the generic Windows OS titlebar with a native frameless window (`decorations: false`, `shadow: true`) integrated directly into AudioMix's themed `TopBar` — reclaiming vertical screen space while supporting native click-and-drag, double-click Maximize/Restore, Windows Aero Snap, themed Minimize / Maximize / Restore / Close-to-Tray buttons, and an auto-hiding window bezel when maximized.

## [1.6.1] - 2026-12-27

### Fixed
- **Mic Mute Synchronization Across SteelSeries Alias HID, Windows & UI (`alias_hid.rs`, `lib.rs`):** Fixed mic mute desyncs by adding 450 ms host-write self-echo suppression on the Alias `0xFFC1` event listener (eliminating duplicate chimes/toasts and rapid-toggle races), retrying transient busy HID writes up to 3 times, serializing all mic mute changes with `mic_mute_lock`, syncing external Windows/Discord/keyboard mute changes back to both the Alias red "X" LED and internal DSP `stream_mute`, re-aligning the Alias LED automatically on USB sleep/wake reconnect, broadcasting `mixer://mic-hw-status` from the UI `MIC` button to Overlay/Mini windows, and preserving live hardware mic mute state across startup and preset loads.

## [1.6.0] - 2026-12-27

### Added
- **DeepFilterNet3 Studio AI Noise Suppression (`denoise.rs`, `protocol.rs`, `DspPanel.tsx`, `ChannelStrip.tsx`, `userDocs.ts`, `README.md`):** Integrated embedded **DeepFilterNet3** (`deep-filter-rt`, pure-Rust `tract-onnx`) as the default Microphone AI noise suppressor for significantly stronger suppression of background videos, music, room ambience, fans, and keyboards. Runs on a dedicated lazy-loaded background worker thread bridged via lock-free SPSC ring buffers so the real-time WASAPI audio callback maintains **zero heap allocations** and **zero blocking locks**, with seamless 10 ms RNNoise fallback & crossfade during initial ~200 ms warm-up, dynamic attenuation limit + studio post-filter (`0–100% / MAX`), and a 1-click **DFNet3 (Studio) / RNNoise (Fast)** engine switcher in the Mic **Gate & AI** panel (with `DFNET3` / `RNNOISE` live chip on the Mic strip).

## [1.5.19] - 2026-12-27

### Fixed
- **Mic Check Signal Detection & Loopback Metering (`graph.rs`, `lib.rs`, `DspPanel.tsx`):** Fixed false **No Signal** results in Mic Check by peak-merging all 60 Hz RT meter frames drained per UI tick (eliminating dropped speech transients), feeding active 5s Mic Test loopback playback into the Mic meter/RTA/LUFS, decoupling Mic metering from headphone Sidetone (`MON`) gain, sampling Mic Check at 60 Hz (`requestAnimationFrame`) with live peak readout and `mic_lufs` fallback, auto-grading Mic level when a 5s **Test Mic Loopback** finishes recording, and auto-clearing any stale **No Signal** banner as soon as live voice is detected.

## [1.5.18] - 2026-12-27

### Changed
- **Aligned Mic Strip Action Row (`ChannelStrip.tsx`, `index.css`):** Placed the Mic strip's **TEST** (5s loopback) button inline in the same 3-button row as **MIC** and **MON** (with matching Streamer Mode spacing and the optional `MON` sidetone mini-slider cleanly above the L/R pan slider), so the fader height, L/R pan sliders, and action buttons align cleanly across all 5 channels.

## [1.5.17] - 2026-12-27

### Fixed
- **Persistent EQ A/B Slots Across Restarts & Presets (`protocol.rs`, `lib.rs`, `DspPanel.tsx`, `App.tsx`, `tauriBridge.ts`, `mixer.ts`):** Moved per-channel EQ A/B compare state (`eq_ab_slot` and `eq_bands_alt`) out of volatile React memory into persisted `ChannelState`, and added atomic `toggle_eq_ab` and `set_eq_bands` Tauri commands that save immediately to `_last_session.json` and sync across windows. Switching to Slot B, dialing in an EQ curve (or picking a Pro EQ preset / Reset), and restarting AudioMix now retains Slot B as active (`A / B · B`) and preserves Slot A intact—and both A and B curves are saved inside named user presets, exports, and full backups with full backward compatibility for older presets.

### Added
- **In-App Uninstall with Profile Retention Options (`lib.rs`, `hooks.nsh`, `AppRouterModal.tsx`, `App.tsx`, `tauriBridge.ts`, `index.css`):** Added an **Uninstall AudioMix** card under **Settings → System & Import** with an interactive confirmation panel offering:
  - **Keep my profiles, presets & settings** *(checked by default)* — preserves `%APPDATA%\AudioMix` (custom presets, EQ curves, app routes, hotkeys) and themes/custom colors, or uncheck for a clean wipe.
  - **Save a full backup (`.json`) first** — optional 1-click backup before uninstalling.
  - **Also remove Virtual Speaker driver (`usbip-win2`)** — optional silent removal of the bundled driver.
  - Automatically restores physical speakers, unmutes any Push-to-Talk mic, and detaches virtual speakers before launching the passive NSIS uninstaller (`/P`), and added `NSIS_HOOK_POSTUNINSTALL` so Windows Settings → Apps uninstall also honors the "Delete application data" choice for `%APPDATA%\AudioMix`.

## [1.5.16] - 2026-12-27

### Fixed
- **Comprehensive Engine, Routing, OS & UI Stability Pass (18 Bug Groups):**
  - **Default Mic Capture & Metering (`audio_host.rs`, `wasapi_sessions.rs`):** Default Microphone (`input_device = None`) now falls back to Windows' actual Default Communications/Multimedia mic (skipping virtual cables) for both live DSP capture and fallback metering.
  - **Atomic Stereo Ring Buffers & Secondary-Output ASRC (`resample.rs`, `audio_host.rs`):** Switched SPSC stereo buffers to atomic `HeapRb<[f32; 2]>` (eliminating L/R channel swaps on underrun/overrun), bridged Stream Mix and unlinked per-channel outputs through `AdaptiveInputConsumer` ASRC, and fixed `#1`/`#2` monitor suffix matching.
  - **48 kHz RNNoise & DSP Robustness (`denoise.rs`, `enhancer.rs`, `leveler.rs`, `graph.rs`):** Added zero-alloc internal 48 kHz resampling for RNNoise on 96 kHz/192 kHz/44.1 kHz DACs, smooth Bass Boost bypass fade without clicks, `NaN` guards in `AutoLeveler` and `MixerGraph`, and unassign Windows stereo pan reset.
  - **Serialized `rebuild_audio` & Unified Exit Teardown (`lib.rs`):** Serialized concurrent audio rebuilds via `rebuild_lock` while releasing `runtime` lock before blocking WASAPI teardown, and routed Tray Quit, `RunEvent::Exit`, and in-app updater launch through an idempotent `cleanup_on_exit` helper.
  - **Windows Sleep/Wake Native Virtual Speaker Recovery & USB/IP Hardening (`lib.rs`, `usbip_audio.rs`):** Auto-reattaches Native Virtual Speakers when USB/IP connections drop across sleep/wake, switched URB header reads to `read_exact_retry`, joined the USB/IP server thread synchronously in `stop_server`, and refined UAC1 volume step resolution to 0.25 dB.
  - **COM Memory Leaks & Drop Order (`policy_config.rs`, `mic_endpoint.rs`, `alias_hid.rs`):** Freed `GetId()` COM strings with `CoTaskMemFree`, wrapped `RoInitialize`/COM pointers in RAII drop guards, moved `ComGuard` last in `SystemMasterMonitor`, read back quantized system master scalar (fixing slider jitter + unlinked double-attenuation), and waited on `GetOverlappedResult` after `CancelIoEx`.
  - **Preset, Backup & Mode-Switch Safety (`presets.rs`, `sonar_import.rs`, `lib.rs`):** Guarded Windows reserved DOS names (`Aux`, `CON`, etc.), `_last_session`, and factory names, switched `_last_session.json` to atomic writes, closed Sonar SQLite snapshot handles before deleting temp files (plus `-wal`/`-shm` copy), validated external cables before detaching Native Speakers, preserved local virtual topology on full backup import, and validated Windows default output switch before mutating state.
  - **Hotkeys, Multi-Window Sync, Canvas DPI & UI Polish (`HotkeyRecorder.tsx`, `hotkey.rs`, `App.tsx`, `OsdToastView.tsx`, `ChannelStrip.tsx`, `DspPanel.tsx`, `EqCanvas.tsx`, `MeterCanvas.tsx`, `TopBar.tsx`, `AppRouterModal.tsx`, `index.css`):** Fixed `NumpadAdd` (`Num+`) hotkey tokenization, added live Main <-> Overlay/Mini `mixer://state-sync` + `get_mini_pinned` + StrictMode cancellation guards, hid `SOLO` on Mic (and cleared `mic.solo` leaving Streamer Mode), prevented Overlay from hijacking `selected_channel`, removed fake "Loaded preset" toast on Output Switch hotkey, reset active preset name on delete, synced `EqCanvas`/`MeterCanvas` on multi-monitor DPI switches, wrapped `.eq-header-bar` cleanly at 1080px, cleared EQ A/B cache on preset loads, cleaned up drag/EQ pointer cancels, and fixed `startMicCheck` / empty `Hidden` filter edge cases.

## [1.5.15] - 2026-12-27

### Added
- **6 New Sleek Studio Themes (`themes.ts`, `index.css` — 30 Themes Total):** Added **Phantom Silver** (CNC-black obsidian & brushed platinum silver), **Jade Noir** (matte jet-ink & imperial jade with subtle gold), **Scarlet Carbon** (motorsport carbon-black & razor scarlet telemetry), **Sapphire Velvet** (midnight onyx & deep royal sapphire), **Champagne Slate** (warm charcoal-taupe audiophile desk & satin champagne), and **Aurora Glass** (polar-obsidian with northern-lights cyan & violet), each with matched EQ canvas, VU meter, and metallic fader palettes.

## [1.5.14] - 2026-12-27

### Fixed
- **Discord Microphone Dropouts / 5-Second Audio Resets (`lib.rs`):** Fixed a self-healing routing loop in `sync_windows_app_endpoints` where Discord's WASAPI loopback capture session (used by Discord Clips / Echo Cancellation on `AudioMix - Game`) caused AudioMix to think `Discord (Voice)` had drifted off `AudioMix - Chat` and re-apply `SetPersistedDefaultAudioEndpoint` every 5 seconds—forcing Discord to repeatedly tear down and reopen both its microphone and playback streams. Drift detection now ignores apps already active on their target endpoint and caps background self-heal to 1 attempt per PID until routes or devices actually change.

## [1.5.13] - 2026-12-26

### Fixed
- **Elevated & Anti-Cheat Game Name Resolution (`wasapi_sessions.rs`):** Added a WASAPI `GetSessionIdentifier()` fallback (`parse_process_info_from_session_id`) whenever `OpenProcess` is denied for Administrator or kernel-anti-cheat-protected games, so those games always appear with their real `.exe` name, keep persistent saved routes across restarts, and trigger Smart Auto-Route (`steamapps\common`, `Binaries\Win64`, etc.) instead of falling back to `PID <number>`.

## [1.5.12] - 2026-12-26

### Changed
- **Settings Navigation Label (`AppRouterModal.tsx`, `userDocs.ts`, `README.md`):** Renamed the **HUD & Ducking** settings tab to **Controls & HUD** (header: *Controls, HUD & Automation*) to accurately cover Global Hotkeys, Push-to-Mute/Talk, OSD Toasts, Audio Chimes, and Auto-Ducking.

## [1.5.11] - 2026-12-26

### Fixed
- **ChatMix Hotkey Action Serialization (`hotkey.rs`):** Fixed `HotkeyAction::ChatMixGame` and `HotkeyAction::ChatMixChat` serde naming (`#[serde(rename = "chatmix_game", alias = "chat_mix_game")]` / `"chatmix_chat"`) so binding **ChatMix → More Game** and **ChatMix → More Chat** hotkeys works without `unknown variant 'chatmix_chat'` errors.

## [1.5.10] - 2026-12-26

### Fixed
- **Reserved & Swallowed Hotkey Detection (`hotkey.rs`, `lib.rs`, `tauriBridge.ts`, `HotkeyRecorder.tsx`):** Added Win32 raw key-state capture (`poll_hotkey_capture` via `GetAsyncKeyState`) and temporary hotkey pause (`set_hotkey_recording`) while recording shortcuts in Settings. Pressing a combo already claimed by Windows or another app (such as `Ctrl+Alt+M`) or by another AudioMix slot now gets detected immediately and shows the exact "already reserved / already assigned" warning instead of silently resetting to "Press keys...", and stabilized `HotkeyRecorder`'s `onChange` ref so background UI refreshes never re-attach key listeners mid-combo.

## [1.5.9] - 2026-12-26

### Fixed
- **Live Mic Signal Without `MON` Enabled (`audio_host.rs`, `lib.rs`, `DspPanel.tsx`):** Kept the WASAPI Shared Mode microphone capture stream open continuously (without monitoring echo while `MON` is OFF) so Mic VU meters, Mic LUFS, Mic RTA spectrum, Noise Gate LED, Compressor GR, 5-second Mic Check, instant 5-second Mic Loopback Test, and Mic Voice Auto-Ducking all work live even when `MON` and Streamer Mode are turned off. Toggling `MON` also no longer triggers an audio stream rebuild.

## [1.5.8] - 2026-12-26

### Fixed
- **EQ `Presets ▾` Popover Visibility (`DspPanel.tsx`, `index.css`):** Rendered the 10-Band EQ `Presets ▾` menu through a `document.body` React portal with fixed viewport-clamped positioning (and changed `.eq-center-pane` to `overflow: visible`) so ancestor clipping never hides the upward-opening preset picker.

## [1.5.7] - 2026-12-26

### Changed
- **Console UI & Ergonomics Polish (7 Refinements) (`DspPanel.tsx`, `ChannelStrip.tsx`, `App.tsx`, `index.css`):**
  - **Upward Unclipped EQ Presets Popover:** Switched `.eq-preset-popover` to open upward above the EQ toolbar (`overflow: visible` on `.dsp-rack`) so all 12 EQ presets remain unobstructed.
  - **Scroll-Free 2-Tab DSP Cards:** Split the right DSP card into **Dynamics** (`Compressor`, `Limiter`) vs **Space & AGC** (`Tone & Space` / `De-Esser`, `Spatial Audio`, `Auto-Leveler`), and split the Mic left card into **Gate & AI** (`Input Gain`, `AI RNNoise`, `Noise Gate`) vs **Mic Tools** (`5s Loopback`, `Mic Check`, `Sidetone Level`), each with live status indicator dots.
  - **Bypassed Module Dimming:** Gently dims sliders (`opacity: 0.42`, lifts on hover) whenever a DSP module (`RNNoise`, `Gate`, `Compressor`, `Limiter`, `De-Esser`, `Spatial Audio`, `Auto-Leveler`) is turned OFF so active vs bypassed processing is unmistakable at a glance.
  - **1-Click Channel Strip DSP Bypass Chips:** Turned the `RNNOISE`, `GATE`, `EQ`, `DE-ESS`, `SPATIAL`, `AGC`, `COMP`, and `LIM` chips on every channel strip into clickable quick-bypass buttons.
  - **Theme-Matched Scrollbars & Custom Range Sliders:** Upgraded scrollbars to sleek 6px theme-tinted tracks/thumbs and styled DSP/Settings/Pan/Sidetone range inputs with recessed tracks and glowing theme-accent thumbs.

## [1.5.6] - 2026-12-26

### Changed
- **Collapsible Theme Picker (`AppRouterModal.tsx`, `index.css`):** Collapsed **Settings → Appearance** to show 6 themes (2 clean rows, always keeping the currently active theme visible) by default with a **Show More Themes (`18 more`) ▾ / Show Fewer Themes ▴** toggle so Custom Accent & Channel Strip Colors stay immediately reachable without scrolling.

## [1.5.5] - 2026-12-26

### Added
- **6 New Sleek Themes (`themes.ts`, `index.css` — 24 Themes Total):** Added **Obsidian & Gold** (matte jet-black & brushed champagne gold), **Stealth Carbon** (smoked gunmetal & ice-teal/silver), **Hyper Violet** (nocturnal obsidian with electric violet & cyan), **Rose Gold Noir** (dark velvet charcoal & satin rose-gold), **Arctic Mint** (deep carbon-teal & glacial mint), and **Espresso Bronze** (dark roasted studio chassis & brushed bronze), each with matched EQ canvas, VU meter, and metallic fader palettes.

## [1.5.4] - 2026-12-26

### Changed
- **1-Click Admin Boot Task Under `System & Import` (`autostart.rs`, `lib.rs`, `AppRouterModal.tsx`):** Removed the redundant `Copy Boot Task` PowerShell clipboard button from the `Virtual Speakers` status bar and replaced it with an optional 1-click **Install Admin Boot Task** button inside **Settings → System & Import → Launch AudioMix on Windows Boot** (registers the elevated Windows Scheduled Task directly via UAC when needed — zero manual PowerShell copy-pasting).

## [1.5.3] - 2026-12-26

### Changed
- **Compact Hotkey OSD Toast Pills (`lib.rs`, `OsdToastView.tsx`, `index.css`):** Shrank the OSD toast window (`248 × 54`, tucked `16px` into the corner) and switched pills to content-hugging `fit-content` sizing with smaller `24px` icon badges and tighter typography so in-game notifications stay unobtrusive.

## [1.5.2] - 2026-12-26

### Fixed
- **Hotkey OSD Toast Visibility & Active Game Monitor Targeting (`capabilities/default.json`, `lib.rs`):** Added `"osd"` to Tauri v2's `capabilities/default.json` window ACL list (fixing `mixer://osd-toast` events being blocked in the OSD webview), ensured `win.show()` runs with `WS_EX_NOACTIVATE` pre-applied so WebView2 paints without stealing game focus, and targeted the active foreground window's monitor (`GetForegroundWindow`) so OSD toasts always appear on your game monitor in multi-monitor setups.

## [1.5.1] - 2026-12-26

### Changed
- **In-App Documentation (`About & Docs`) & Plain-English `README.md` (`userDocs.ts`, `AppRouterModal.tsx`, `README.md`, `index.css`):** Replaced the old FAQ accordion with a searchable, topic-filtered **AudioMix User Guide & Documentation** inside **Settings → About & Docs**, and rewrote `README.md` in clear, approachable plain English covering every feature through `v1.5.0` (Pro EQ Presets, Spatial Audio, Auto-Leveler, Mic 5s Loopback & Sidetone, Click-Through OSD Toasts, Audio Chimes, Push-to-Mute/Talk, Smart Auto-Routing, and shortcuts).

## [1.5.0] - 2026-12-26

### Added
- **Pro Game & Voice EQ Preset Library (`eqPresets.ts`, `DspPanel.tsx`):** Added a searchable 1-click **Presets ▾** popover right on the 10-Band EQ toolbar with 12 studio-tuned EQ curves across **Gaming** (*FPS Footsteps*, *CS2 Competitive*, *Valorant Tactical*, *Warzone / BR*, *RPG / Open World*), **Voice & Mic** (*Broadcast / Podcast Mic*, *Warm Radio Voice*, *Crisp Discord Comms*, *Headset Mic Fix*), and **Media & Reference** (*Cinema Bass*, *Music V-Shape*, *Flat Reference*), complete with mini SVG curve sparklines and full A/B compare support.
- **Click-Through Hotkey OSD Toasts (`lib.rs`, `OsdToastView.tsx`, `AppRouterModal.tsx`):** Added a dedicated transparent, click-through, non-focus-stealing (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT`) corner toast overlay that pops up over full-screen games when global hotkeys, Push-to-Mute/Talk, SteelSeries Alias mute, output switches, or profile loads fire, with corner placement, duration, and live **Test Toast** controls in **Settings → HUD & Ducking**.
- **Synthesized Real-Time Audio Chimes (`chime.rs`, `graph.rs`, `lib.rs`, `AppRouterModal.tsx`):** Added a zero-allocation, zero-file RT sine/harmonic chime synthesizer mixed into Personal headphones only (never audible on Stream Mix / OBS) for Mic Mute / Push-to-Talk, Output Switch, ChatMix, and Profile changes, with volume, per-event toggles, and **Test Chime** controls.
- **Live 5-Second Processed Mic Loopback Recorder & Dedicated Sidetone Slider (`graph.rs`, `audio_host.rs`, `ChannelStrip.tsx`, `DspPanel.tsx`):** Added a pre-allocated zero-alloc 5-second loopback tester on the `Mic` strip & DSP panel so you can hear your exact processed chain (RNNoise → Gate → EQ → De-Esser → AGC → Compressor → Limiter) looped in your headphones, automatically waking the mic capture stream if needed, alongside a dedicated **Sidetone (`MON`) Level** slider independent from your Discord/OBS mic fader.
- **Per-Channel Headphone Spatial Audio (`spatial.rs`, `graph.rs`, `DspPanel.tsx`, `ChannelStrip.tsx`):** Added an optional, OFF-by-default per-channel binaural crossfeed & virtual stage DSP processor (for `Game`, `Chat`, `Media`, and `Aux`) with 3 modes (**FPS Wide**, **Crossfeed**, **Cinema**), **Immersion** and **Distance** sliders, centered <140 Hz sub-bass anchoring, and true bit-exact zero-cost bypass when OFF. Verified with unit test `test_spatial_audio_bypass_crossfeed_and_wide_stage`.
- **Per-Channel Auto-Leveler / RMS AGC (`leveler.rs`, `graph.rs`, `DspPanel.tsx`, `ChannelStrip.tsx`):** Added a zero-allocation stereo RMS loudness leveler with a fast 25 ms speech-activity detector that freezes on silence (preventing room noise pumping) and smoothly balances loud/quiet voices on `Chat` or inconsistent videos on `Media`, with live gain telemetry, Target Level, and Max Boost controls. Verified with unit tests `test_auto_leveler_boosts_quiet_tames_loud_and_freezes_on_silence` and `test_chime_synth_generates_bounded_finite_audio_and_decays_to_silence`.

### Fixed
- **UTF-8 Hardening for In-App Update Checker (`lib.rs`):** Forced `[Console]::OutputEncoding = [System.Text.Encoding]::UTF8` and stripped stray BOM/control bytes in `check_for_updates` so Unicode characters (such as arrows or symbols) in GitHub Release notes can never get transcoded into CP437 control bytes (`0x1A`/`0x1D`) and break JSON parsing.

## [1.4.1] - 2026-12-26

### Fixed
- **Edge-Case Audit Fixes (6 Bugs Resolved) (`lib.rs`, `hotkey.rs`, `HotkeyRecorder.tsx`):**
  - **Restore Open Mic on Quit From Push-to-Talk:** Unmutes hardware mic + Alias LED in `tray_quit` when Push-to-Talk was armed so exiting AudioMix never strands your microphone muted.
  - **Live Tray & Multi-Window Sync on Device Changes:** Added `mixer://devices-changed` emit and `refresh_tray_ui` to `set_output_device`, `set_channel_output_device`, and `set_channel_input_device` so switching devices from Settings, channel strips, or the Game Bar HUD / Mini dropdown updates both the system tray `✓` checkmark and the Top Bar `A ↔ B` label immediately.
  - **Complete Key-Parser Parity:** Added `CapsLock` to `parse_hotkey_spec` and `Win` (`VK_LWIN` / `VK_RWIN`) to `parse_push_to_vks` so every key combo captured by `HotkeyRecorder` parses cleanly on the backend.
  - **Live PID Pruning in Endpoint Routing Caches:** Prunes closed PIDs from `applied_pid_devices` and `pid_heal_times` on every sync pass so Windows PID recycling over multi-day uptimes never matches a stale routing entry.
  - **Push-to-Talk Mute Alignment on Full Backup Restore:** Automatically mutes or unmutes the hardware mic in `import_full_backup` when restoring a backup that arms or disarms Push-to-Talk.
  - **Prevent Space/Enter Double-Trigger in `HotkeyRecorder`:** Blurs the recorder button and suppresses `Space`/`Enter` `keyup` on finish so recording combos with `Space` never immediately re-arms recording.

## [1.4.0] - 2026-12-25

### Added
- **Push-to-Mute / Push-to-Talk Global Mic Hold Key (`protocol.rs`, `hotkey.rs`, `lib.rs`, `HotkeyRecorder.tsx`, `AppRouterModal.tsx`, `index.css`):** Added a zero-hook, Condvar-idle Win32 `GetAsyncKeyState` hold monitor supporting **Push-to-Mute** (temporarily mutes hardware mic + SteelSeries Alias LED while held and restores prior mute state on release) and **Push-to-Talk** (keeps mic muted until held, with configurable `0–800 ms` release tail delay so syllables never clip). Supports any keyboard key (`CapsLock`, `RightCtrl`, `V`, `Pause`, `F1–F24`, Numpad) and side mouse buttons (`Mouse4`, `Mouse5`, `Mouse3`) via live click-to-record capture or quick-pick chips inside **Settings → HUD & Ducking**.

## [1.3.0] - 2026-12-25

### Added
- **Smart Auto-Routing Rules (`protocol.rs`, `wasapi_sessions.rs`, `lib.rs`, `AppRouterModal.tsx`, `App.tsx`):** Automatically routes newly launched unassigned playback apps based on executable path and process heuristics — games (Steam, Epic, Riot, Battle.net, XboxGames, GOG, EA, Ubisoft, Rockstar, Unreal Shipping binaries, excluding utilities like Wallpaper Engine) → **`GAME`**, browsers & music players → **`MEDIA`**, and voice/comms apps → **`CHAT`**. Respects manual unassignments (`auto_route_ignored` with a 1-click Reset chip) and includes per-category toggle chips inside **Settings → App Routing**. Verified with new unit test `test_classify_smart_auto_route_games_media_chat_and_exclusions`.
- **Interactive Custom Key-Capture Hotkey Recorder (`HotkeyRecorder.tsx`, `hotkey.rs`, `AppRouterModal.tsx`, `index.css`):** Replaced fixed hotkey dropdowns in **Settings → HUD & Ducking** with an interactive **"Click & press any key combo..."** recorder (showing live held modifiers, styled keycaps, `×` clear button, and `Esc` cancel without closing the modal) and expanded Win32 `RegisterHotKey` parsing to support `F1–F24`, Numpad keys (`Num0–Num9`, `Num+`, `Num-`, `Num*`, `Num/`, `Num.`), navigation keys (`Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`), `Backspace`, and punctuation keys.

## [1.2.4] - 2026-12-25

### Fixed
- **Self-Healing Per-App Virtual Speaker Routing (`wasapi_sessions.rs`, `policy_config.rs`, `lib.rs`):** Tracked each active playback session's actual Windows render endpoint (`active_endpoints`), cleared stale PID endpoint caches on virtual speaker attach/reconnect, routed `eCommunications` alongside `eMultimedia`/`eConsole`, and added live drift detection in `sync_windows_app_endpoints()` so if Windows PnP or an installer upgrade ever lands an app (such as Firefox or YouTube Music) on the wrong virtual speaker (e.g. `AudioMix - Aux` instead of `AudioMix - Media`), AudioMix automatically moves it back onto its assigned channel within seconds.

## [1.2.3] - 2026-12-25

### Added
- **1-Click Output Switcher (`A ↔ B`) in Game Bar HUD & Pinned Mini Widget (`MiniConsole.tsx`, `App.tsx`, `TopBar.tsx`, `types/mixer.ts`, `index.css`):** Added the 1-click Headphones ↔ Speakers toggle button to both the Game Bar HUD top command pill and the Pinned Mini Widget footer, and improved `shortDeviceLabel()` so monitor outputs display cleanly (e.g. `ASUS VG34V` instead of `ASUS VG34V (NV…`) while keeping headset names crisp (`SteelSeries Alias`).

## [1.2.2] - 2026-12-25

### Fixed
- **In-Game Global Hotkeys Row Layout (`index.css`):** Raised specificity to `.settings-card select.extra-hotkey-select` (`width: 156px; flex-shrink: 0`) with `flex: 1` on `.extra-hotkey-info` so `.settings-card select { width: 100% }` no longer crushes hotkey titles and descriptions on the left of **Settings → HUD & Ducking**.

## [1.2.1] - 2026-12-25

### Fixed
- **Zero-Shift Update Checker Card (`AppRouterModal.tsx`, `index.css`):** Locked the **Check for Updates** button width (`136px`), always-rendered the status banner at a fixed `36px` height, and docked the **Install vX.Y.Z** button inside the right side of the status bar so clicking **Check for Updates** never resizes or shifts any buttons or the FAQ section below.

## [1.2.0] - 2026-12-25

### Added
- **6 New Curated Preset Themes (`themes.ts`, `index.css`, `AppRouterModal.tsx` — 18 Themes Total):** Added **Phosphor Matrix** (retro CRT obsidian & neon phosphor green), **Tokyo Night** (storm-indigo deck & electric sapphire/violet), **Solar Flare** (volcanic espresso & sunset coral-gold), **Cobalt Pro** (mastering navy & electric cobalt blue), **Moss & Copper** (deep botanical cedar & brushed warm copper), and **Mocha Pastel** (cozy Catppuccin Mocha slate with mauve & peach), complete with live EQ/Meter canvas palettes.

## [1.1.2] - 2026-12-25

### Fixed
- **Seamless Single-Window In-App Updates (`lib.rs`):** Updated `download_and_run_update` to launch the downloaded NSIS setup with `/P /UPDATE /R` so in-app updates upgrade AudioMix directly in place with a single automatic progress bar and auto-relaunch — no separate uninstaller window or multi-step wizard prompts.

## [1.1.1] - 2026-12-25

### Added
- **Dedicated `About & FAQ` Tab (`AppRouterModal.tsx`, `index.css`):** Moved the version badge, live **Check for Updates** / 1-click **Install** controls, and **GitHub Releases** button into a dedicated 7th Control Center tab (**About & FAQ**) alongside an interactive collapsible 8-topic FAQ covering Native Virtual Speakers, App Routing & Discord splitting, Per-App Trim, Game Bar HUD & Global Hotkeys, 1-Click Output Switching & Keyboard Volume Sync, Auto-Ducking Ping Filter, Hardware Mic Mute Sync, and Preset/Backup storage.

### Fixed
- **Fixed-Width Peak & Trim Readouts in App Routing (`index.css`):** Locked `.app-card-stats` (`width: 58px`) and `.app-trim-pct` (`width: 32px`) with `tabular-nums` so jumping from single-digit (`Peak 2%`) to double/triple-digit peaks (`Peak 48%` / `Peak 100%`) never shifts the mute button or trim slider horizontally.

## [1.1.0] - 2026-12-25

### Changed
- **Top Bar Brand Subtitle (`TopBar.tsx`):** Updated the subtitle under `AUDIOMIX` from `Real-Time Rust DSP Console` to `Digital Audio Console`.

### Fixed
- **Silky-Smooth Per-App Trim Slider Dragging (`lib.rs`, `App.tsx`, `AppRouterModal.tsx`, `tauriBridge.ts`, `index.css`):** Eliminated trim slider jumpiness by coalescing `set_app_trim` on the 40 Hz background session worker (instead of blocking/racing full WASAPI `enumerate_and_sync` calls per drag tick), adding a 700 ms optimistic override guard so background session broadcasts never snap a dragged slider back, stabilizing App Routing row order so pausing/resuming apps don't jump rows, widening the trim slider with `1%` resolution, and adding mouse-wheel fine-tuning.
- **Suppress Stray `USBip` Shortcuts on Fresh Install (`windows/setup-helper.ps1`):** Added Inno Setup's `/NOICONS` flag when running the bundled `USBip-0.9.8.1-x64.exe` driver installer (plus cleanup of any stray `USBip` Start Menu/Desktop shortcuts) so fresh installs only create AudioMix shortcuts.
- **Native Win32 File Open Dialog for Import Preset & Restore Backup (`lib.rs`, `TopBar.tsx`, `AppRouterModal.tsx`):** Replaced WebView2's `<input type="file">` picker (which can fail silently under elevated Administrator WebView2) with a native Win32 `GetOpenFileNameW` dialog (`pick_json_file`) anchored directly to the AudioMix window and defaulting to your `Downloads` folder.

### Added
- **1-Click Output Switcher (Headphones ↔ Speakers) (`protocol.rs`, `lib.rs`, `TopBar.tsx`, `AppRouterModal.tsx`, `App.tsx`, `index.css`):** Pin two favorite physical playback outputs (`quick_output_a` / `quick_output_b`) in **Settings → Audio Devices** (or click the Top Bar **`A ↔ B`** pill to auto-seed your top two outputs) and flip instantly between headphones and monitor speakers in one click or via global hotkey.
- **Extra Zero-CPU Global In-Game Hotkeys (`hotkey.rs`, `protocol.rs`, `lib.rs`, `AppRouterModal.tsx`, `App.tsx`):** Upgraded `GlobalHotkeyManager` (`RegisterHotKey` + `GetMessageW`) to manage 6 simultaneous system-wide bindings with cross-action duplicate detection, rollback on failure, and arrow/bracket/function key support — adding **Mic Mute Toggle** (syncs hardware mute + Alias LED + tray badge), **Master Mute Toggle** (syncs Master Bus + Windows system mute), **ChatMix → More Game (`-15%`)**, **ChatMix → More Chat (`+15%`)**, and **Output Switch (A ↔ B)** alongside the Game Bar HUD hotkey in **Settings → HUD & Ducking**.
- **Per-App Volume Trim & Mute Within a Channel (`protocol.rs`, `wasapi_sessions.rs`, `lib.rs`, `AppRouterModal.tsx`, `App.tsx`, `index.css`):** Added persistent per-app `0–100%` trim sliders and individual app mute buttons directly inside **Settings → App Routing** (`app_trims` multiplied onto Windows `ISimpleAudioVolume`, double-click slider to reset to `100%`), working seamlessly in both Native Virtual Speakers mode and App-Mix mode so you can balance individual apps sharing the same channel (e.g. YouTube vs. Spotify on `MEDIA`).
- **In-App Update Checker, 1-Click Installer Download & GitHub Actions Auto-Release CI (`lib.rs`, `AppRouterModal.tsx`, `.github/workflows/release.yml`):** Added live **Check for Updates** (`check_for_updates`) and 1-click **Download & Install** (`download_and_run_update`, restricted to trusted GitHub Release URLs, with graceful private-repo fallback) inside **Settings → System & Import**, plus a Windows GitHub Actions release workflow (`.github/workflows/release.yml`) that runs all Rust DSP tests, stages `USBip-0.9.8.1-x64.exe`, builds `AudioMix_*_x64-setup.exe`, and publishes it automatically whenever a `v*` or `audio_v*` tag is pushed.
- **Export Confirmation Popup with "Show in File Explorer" (`lib.rs`, `tauriBridge.ts`, `App.tsx`, `index.css`):** Exporting a preset (`.audiomix.json`) or full backup (`audiomix-backup-YYYY-MM-DD.json`) now writes directly to your Windows `Downloads` folder (auto-numbering if a file with that name exists) and displays a confirmation toast with a 1-click **Show in File Explorer** button (`explorer.exe /select,"<path>"`) that highlights the exact exported file.

## [1.0.0] - 2026-12-24

### Added
- **About & Releases Check (`AppRouterModal.tsx`, `lib.rs`):** Added installed app version display (`v1.0.0`) in the Control Center sidebar footer and an **About AudioMix & Updates** card in **System & Import** with a 1-click GitHub Releases button, synced package/crate/installer versions to `1.0.0`, and pruned unused legacy theme popover CSS from `src/index.css`.
- **Self-Contained All-in-One Windows Setup Installer (`tauri.conf.json`, `windows/hooks.nsh`, `windows/setup-helper.ps1`, `scripts/build-installer.ps1`, `autostart.rs`, `presets.rs`, `lib.rs`):**
  - Configured a per-machine Tauri v2 NSIS Windows Setup (`AudioMix_0.1.0_x64-setup.exe`) that installs **AudioMix**, bootstraps **Microsoft Edge WebView2 Runtime** if missing, bundles and silently installs the official EV-signed **`usbip-win2` (`USBip-0.9.8.1-x64.exe`)** kernel USB bus driver if not yet installed, registers the elevated **`AudioMixAutostart`** Windows Scheduled Task (zero UAC prompts on boot, removing any duplicate `HKCU\...\Run` entry), and launches the elevated engine immediately.
  - Added first-run automatic activation in `lib.rs` (`!has_saved_session()`) so fresh installations automatically enable all 4 built-in Native Virtual Speakers (`GAME`, `CHAT`, `MEDIA`, `AUX`) mapped to the user's active physical speakers/headset out of the box.
  - Added permissive Win32 SDDL security attributes (`D:(A;;GA;;;AU)S:(ML;;NW;;;LW)`) on the single-instance mutex and wake event in `autostart.rs` so non-elevated Desktop/Start Menu shortcuts and the installer Finish page can seamlessly restore and focus the elevated `AudioMixAutostart` tray instance.
  - Added clean upgrade (`NSIS_HOOK_PREINSTALL`) and uninstall (`NSIS_HOOK_PREUNINSTALL`) hooks that stop running instances, detach AudioMix virtual USB/IP ports cleanly, and unregister `AudioMixAutostart`.

### Changed
- **Redesigned Streamlined Top Bar & Unified 6-Tab AudioMix Control Center (`TopBar.tsx`, `AppRouterModal.tsx`, `App.tsx`, `index.css`):**
  - Decluttered the Top Control Bar into clean grouped studio controls: **Preset Switcher + Save + `⋯` overflow menu** (Export / Import / Delete), **`Streamer` & `Ducking`** live toggles, **`Mini` & `Settings`**, and the live **DSP Telemetry Pill** — eliminating crowded buttons and right-edge clipping.
  - Replaced the single long-scrolling `Apps & Devices` wall and cramped theme popover with a unified two-pane **AudioMix Control Center** (`Esc` to close) featuring 6 focused sidebar tabs: **App Routing** (live search, channel filter pills, live mini signal level bars, segmented channel route buttons, Hidden Apps restore), **Audio Devices** (Personal & Stream output hero cards, smart per-channel overrides only when unlinked, Microphone hero card, collapsible Advanced external inputs), **Virtual Speakers** (4-channel live status tiles, driver/admin badges, onboarding stepper, Copy Boot Task), **HUD & Ducking** (visual shortcut keycap grid, modern voice-priority toggle chips & 2×2 sliders), **Appearance** (3-column 12-theme visual swatch grid + custom accent & channel color tiles), and **System & Import** (`Boot on Login`, SteelSeries GG Importer, Full Settings Backup/Restore, and `Test Gen`).
- **Major CPU Usage Optimization Across Rust Engine & WebView2 UI (`lib.rs`, `usbip_audio.rs`, `wasapi_loopback.rs`, `wasapi_sessions.rs`, `mic_endpoint.rs`, `MeterCanvas.tsx`, `EqCanvas.tsx`, `TopBar.tsx`, `MiniConsole.tsx`, `DspPanel.tsx`, `App.tsx`):**
  - **Visibility-Gated IPC, FFT & LUFS:** Stopped broadcasting `mixer://meters`, `mixer://spectrum`, and `mixer://sessions` to hidden `"main"` and `"overlay"` WebViews, skipped 1024-pt FFT and BS.1770-4 LUFS math while hidden, and slowed background telemetry wakeups from 60 Hz → 40 Hz (visible) / 20 Hz (hidden in tray) while preserving full Auto-Ducking and keyboard volume sync.
  - **Zero-Idle Background COM & Loopback:** Gated `wasapi_loopback` capture so it sleeps completely when hidden or when Native Virtual Speakers are active; added `WindowsMeterSampler::sample_filtered()` to skip all render endpoint/session COM polling in Native Virtual Speakers mode and pause completely when hidden with ducking off; replaced 20 Hz COM create/destroy in system volume sync with a persistent cached `SystemMasterMonitor` handle (`IAudioEndpointVolume`); eliminated `HighResPacer` busy-spin (`spin_loop()`) on all 4 USB/IP audio threads in favor of pure kernel `CreateWaitableTimerExW` waits.
  - **Zero-Idle WebView2 Canvases & Throttled Repaints:** Paused all `requestAnimationFrame` loops and `setInterval` timers on `document.hidden`, capped active `MeterCanvas` repaints to ~30 FPS and `EqCanvas` RTA repaints to ~24 FPS with idle-silence repaint skipping, and added equality checks on React telemetry state updates.

### Fixed
- **NSIS Installer Pre-Install Process Termination (`windows/hooks.nsh`, `windows/setup-helper.ps1`):** Replaced the inline PowerShell snippet in `NSIS_HOOK_PREINSTALL` (where NSIS expanded `$` variables and `\"` quotes, preventing it from stopping AudioMix before Tauri's `CheckIfAppIsRunning` check) with direct `"$SYSDIR\taskkill.exe" /F /T /IM audiomix.exe` + a dedicated `PreInstall` action in `setup-helper.ps1` to detach USB/IP ports cleanly on upgrades and uninstalls.
- **Edge-Case Audit Fixes (`presets.rs`, `autostart.rs`, `hotkey.rs`, `mic_endpoint.rs`, `lib.rs`, `ChannelStrip.tsx`, `AppRouterModal.tsx`):**
  - **Excluded `_last_session.json` from User Presets:** Skipped `_last_session.json` in `list_all_presets()`, `load_preset_by_name()`, and `delete_user_preset()` so active/imported sessions never leak as ghost presets or risk deleting `_last_session.json`.
  - **Unified Task Scheduler & Registry Boot Startup Toggle:** Updated `is_autostart_enabled()` and `set_autostart_enabled()` to detect and manage the elevated `AudioMixAutostart` Windows Scheduled Task (while keeping `HKCU\...\Run\AudioMix` removed when the scheduled task exists, preventing duplicate startup entries).
  - **Preset JSON / Backup / Sonar Import Parity:** Preserved `native_virtual_speakers`, `virtual_dsp_mode`, `channel_virtual_sinks`, `ducking`, and `overlay_hotkey` in `import_preset_json()`; live-re-registered `overlay_hotkey` and set `master_sync_dirty` in `import_full_backup()`; synced `mic_vol_dirty` and `master_sync_dirty` in `import_steelseries_sonar()`.
  - **Hotkey Rollback on Failed Update:** Restores the previous working global hotkey registration in `hotkey.rs` if the user picks a shortcut already reserved by Windows or another app.
  - **Consistent Physical Output Filtering:** Filtered `[V]` virtual speakers out of `ChannelStrip` and `AppRouterModal` Personal/Playback output dropdowns when Virtual DSP / Native Speakers mode is active (matching `MiniConsole`).
  - **Safe Master Volume Sync Across Default-Device Switches:** Added `SystemMasterMonitor::get_checked()` (`endpoint_switched` detection) and `rt.master_sync_dirty = true` on `virtual_reconnect` so Windows default-device switches push AudioMix's Master Bus level onto the newly active endpoint instead of letting an old endpoint volume overwrite AudioMix.
- **Prevent `--minimized` Background Launches From Stealing Focus (`autostart.rs`, `lib.rs`):** Updated `SingleInstanceGuard::acquire(!start_minimized)` so secondary `--minimized` / `--background` startup triggers (e.g. duplicate `HKCU\...\Run` and Task Scheduler boot entries) exit silently instead of firing `Local\AudioMixDesktopMixerShowWindow` and popping the existing AudioMix window to the foreground.
- **Audio Glitches & Distortions During Heavy App/Game Launches (`rt_priority.rs`, `audio_host.rs`, `usbip_audio.rs`, `resample.rs`):**
  - Added `disable_windows_eco_qos()` (`SetProcessInformation(ProcessPowerThrottling)` opting out of both `PROCESS_POWER_THROTTLING_EXECUTION_SPEED` and Windows 11's `PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION`) at startup so Windows 11 never demotes minimized AudioMix onto throttled E-cores or downgrades its high-res USB/IP timer, while keeping normal process priority for UI/polling threads so AudioMix never competes with games.
  - Added RAII `MmcssAudioGuard` (`AvSetMmThreadCharacteristicsW("Pro Audio")` + `AVRT_PRIORITY_CRITICAL`) on ONLY the 5 real-time audio threads (the `cpal` WASAPI output callback thread and all 4 USB/IP isochronous audio receiver threads) so launching browsers/games can never preempt audio.
  - Widened native virtual speaker jitter buffer headroom from 21 ms (`1024` frames) to 30 ms (`1440` frames) and tightened `HighResPacer` final spin below 200 µs. Verified via new unit test `test_mmcss_pro_audio_and_eco_qos_registration`.
- **Subtle Audio Distortion, Grain & Micro-Glitches in Native Virtual Speakers Pipeline (`usbip_audio.rs`, `resample.rs`, `dynamics.rs`):**
  - **High-Resolution Monotonic USB/IP Pacing:** Replaced 15.6 ms `std::thread::sleep` with a per-stream Windows `CreateWaitableTimerExW(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION)` (~0.5 ms wake precision + sub-350 µs final spin) and a strictly monotonic USB frame timeline (`prev + pkt_ms`) so 10 ms USB audio packets stay locked to an exact 48,000 Hz stream with zero buffer starvation or clock slip.
  - **Bit-Exact 1:1 Pass-Through & 4-Point Catmull-Rom Cubic ASRC:** Added a ~1.7-second EMA fill smoother with a `±512`-frame deadband so matched 48 kHz USB/IP streams copy **bit-for-bit (`step == 1.0`)** with zero 100 Hz FM pitch modulation or linear-interpolation aliasing, upgraded fractional resampling to 4-point Catmull-Rom cubic Hermite interpolation (`±0.05%` max slew), and doubled native virtual ring capacity to `8192` frames (`1024`-frame prime/target). Verified with new unit tests (`test_asrc_bit_exact_passthrough_under_10ms_bursts`, `test_asrc_cubic_resampling_44k1_to_48k_low_distortion`).
  - **Zero-Allocation 1.5 ms Lookahead Brickwall Limiter:** Added a fixed 128-sample lookahead ring buffer and smooth 0.5 ms attack envelope to `Limiter` so EQ-boosted peaks (such as `+6 dB` bass curves) glide smoothly under the ceiling without single-sample corner-clipping fuzz.
- **Reliable Repeated Game Bar Overlay Toggles (Dedicated `"overlay"` Window):** Moved the Game Bar HUD into its own pre-created hidden frameless `WebviewWindow` (`"overlay"`, `index.html?view=overlay`) with permanent `decorations(false)`, `skip_taskbar(true)`, `WS_EX_TOOLWINDOW`, `WS_EX_LAYERED` (92% translucent glass), `DWMWCP_ROUND`, and `SetWindowPos(HWND_TOPMOST, ...)` promotion on every show — eliminating the Windows style-reset bug where morphing the `"main"` window worked once and reverted to a plain mini window on subsequent hotkey presses, while keeping `"main"` completely untouched and live-synced across focus and `storage` events.
- **Responsive Compact-Window Layout (Zero Fader/Pan Overlap & Clean Single-Row Controls):** Reduced `.vertical-fader-wrap` / `.meter-canvas-wrap` minimum height from `90px` to `44px` (`MeterCanvas` down to `36px`) with `overflow: hidden` on `.strip-fader-area`, scaled `.apps-tray-box` smoothly via `clamp(36px, 7vh, 62px)`, kept 10-band EQ readouts on one crisp non-wrapping line (`.eq-band-readout`), and added responsive `@media` width (`<= 1420px`, `<= 1240px`) and height (`<= 780px`) breakpoints so Top Bar, Mixer Strips, Master Bus, and the DSP Rack stay cleanly aligned down to `1040 × 640`.
- **Horizontal Overflow in `Apps & Devices` Modal Grids:** Switched `.device-grid`, Playback Channel Outputs (`4-col`), and Channel Input Endpoints (`5-col`) to `minmax(0, 1fr)` with `min-width: 0` on `.modal-body .dsp-module-card` and `width: 100%; min-width: 0; max-width: 100%` on `.modal-body select` so long device names truncate cleanly instead of pushing `AUX OUT` and `MIC` off-screen into a horizontal scrollbar. Also hid the `Run as Admin to Attach` badge once Native Virtual Speakers are already attached and live.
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
- **Adaptive Horizontal Faders & Stereo VU Meters on Compact Windows (`<= 800px` Height):** Automatically switches all channel strips (`GAME`, `CHAT`, `MEDIA`, `AUX`, `MIC`) and `MASTER BUS` from tall vertical faders to sleek full-width horizontal faders (with `0 dB` unity tick at 75%) and horizontal stereo L/R VU meters (`MeterCanvas` `orientation="horizontal"`) whenever the window is resized shorter (`<= 800px`), seamlessly returning to classic vertical console faders when maximized or taller.
- **Comprehensive Feature Documentation (`README.md`):** Expanded `README.md` into a full section-by-section feature reference covering the Top Control Bar, Channel Strips, Master Bus & ChatMix, DSP Rack (RNNoise, Gate, 10-Band EQ + A/B Compare, Compressor, Limiter), `Apps & Devices` Modal, SteelSeries GG Importer, System Tray & Persistence, and Real-Time Audio Architecture.
- **Post-Fader / Post-Mute Windows Session VU Meters:** Scaled per-session `IAudioMeterInformation` peaks by each session's `ISimpleAudioVolume` (returning `0.0` when muted) so channel VU meters accurately reflect mute and fader attenuation.

### Added
- **Two-Way Windows System Volume & Keyboard Volume Key Sync (`mic_endpoint.rs`, `usbip_audio.rs`, `lib.rs`, `App.tsx`):**
  - Tied Windows' default playback endpoint volume & mute (`IAudioEndpointVolume`, controlled by keyboard `Vol+` / `Vol-` / `Mute` media keys, volume wheels, and the Windows taskbar slider) two-way to AudioMix's **Master Bus** (`personal_master_fader` & `personal_master_mute`) at ~20 Hz with live UI updates (`mixer://master-sync`) across both the Full Console and the Game Bar HUD overlay.
  - Mapped Windows `0%..100%` smoothly onto AudioMix's `0.0..=0.75` (`-∞` to `0.0 dB` unity) Master range while preserving manual `+0.1..+12 dB` DSP boosts above unity, removed single-channel UAC1 mute override in `usbip_audio.rs` so keyboard mute/volume scales all 4 native virtual channels (`GAME`, `CHAT`, `MEDIA`, `AUX`) uniformly with zero double-attenuation.
- **6 New Curated Console Themes (`themes.ts`, `index.css` — 12 Themes Total):** Added **Crimson Tactical** (stealth obsidian & esports crimson), **Arctic Nord** (polar night slate & glacial frost blue), **Velvet Dracula** (twilight charcoal with electric lavender & pink), **Sakura Dusk** (lo-fi plum & cherry blossom rose), **Abyssal Deep** (deep-sea navy & bioluminescent teal), and **Matte Titanium** (neutral monochrome mastering console), with live EQ/Meter canvas repainting and a smoothly scrollable Theme Picker popover.
- **System-Wide Global Hotkey & Upgraded Quick-Mixer Overlay (`Ctrl+Alt+M` default, `hotkey.rs`, `MiniConsole.tsx`):**
  - Added a zero-CPU Win32 global hotkey engine (`src-tauri/src/hotkey.rs`, `RegisterHotKey` + `GetMessageW` with live re-registration via `PostThreadMessageW`) so pressing **`Ctrl+Alt+M`** (customizable in **Apps & Devices**: `Ctrl+Alt+M`, `Win+Alt+A`, `Alt+Shift+M`, `Ctrl+Shift+A`, `Ctrl+Alt+A`, `F9`, or `Disabled`) from any app or borderless game toggles AudioMix's always-on-top Quick-Mixer Overlay even while AudioMix is minimized to the system tray (`Esc` or repeating the hotkey hides it cleanly back to the tray; clicking the tray icon restores the full console).
  - Upgraded `MiniConsole.tsx` into a true **per-pixel transparent Xbox Game Bar HUD overlay** (`WebviewWindowBuilder::transparent(true)`, `shadow(false)`, `decorations(false)`, `skip_taskbar(true)`, `WS_EX_TOOLWINDOW`, active-monitor detection via `MonitorFromPoint`):
    - **Unpinned (`Ctrl+Alt+M`):** Covers the active monitor with a subtle dark scrim (`rgba(4, 7, 13, 0.28)`), floating Top-Center Game Bar Command Pill, and centered frosted-glass **Audio Mixer Widget** (default `48%` dark glass background with live **`20%–88%` Background Transparency Slider** while keeping all channel names, app pills, sliders, VU meters, and buttons 100% sharp and opaque). Clicking anywhere outside the widgets, pressing `Esc`, or pressing the hotkey dismisses straight back into your game.
    - **Pinned (`Pin` button):** Shrinks the transparent window tightly around just the floating frosted-glass Audio Mixer Widget (top-right, draggable anywhere over your game, zero scrim) so you can monitor and tweak channels while playing.
- **Built-In AudioMix Native Virtual Speakers (`usbip_audio.rs` — Zero 3rd-Party Virtual Cable Apps):**
  - Implemented a pure-Rust **USB/IP v0x0111 + USB Audio Class 1.0 (UAC1)** server directly inside `crates/audio-engine/src/usbip_audio.rs` exporting 4 **playback-only** 48 kHz 16-bit stereo USB speakers (`AudioMix - Game`, `AudioMix - Chat`, `AudioMix - Media`, `AudioMix - Aux`) via Microsoft's built-in `usbaudio.sys` and the official EV-signed `usbip-win2` bus driver.
  - Wired lock-free direct PCM delivery (`AdaptiveInputProducer` → `AdaptiveInputConsumer` → `MixerGraph`) into `src-tauri/src/audio_host.rs` and `src-tauri/src/lib.rs` with zero fake microphones, ~10 ms latency, true post-DSP/post-fader VU metering and live post-EQ RTA spectrum, automatic startup attach, and automatic detach + physical speaker restoration on disable or tray quit.
  - Upgraded the `Apps & Devices` modal (`AppRouterModal.tsx`) with a guided **AudioMix Native Virtual Speakers** setup panel (driver & Windows Admin elevation detection badges, 1-click **Download usbip-win2 (GitHub Releases)** button, auto-detected **Run Downloaded `USBip-*.exe`** launcher, 3-step first-time walkthrough, 4 live channel status indicators, 1-click Enable/Disable, and dynamic **Copy Boot Task** PowerShell helper using the live `audiomix.exe` path) and updated `DspPanel.tsx` `● LIVE DSP` indicators.
  - Added spec-validation and end-to-end TCP USB/IP Isochronous OUT PCM unit tests (`test_uac1_descriptors_and_lengths_are_spec_valid`, `test_usbip_devlist_import_and_iso_pcm_delivery`).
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
