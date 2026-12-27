# AudioMix — Low-Latency Desktop Audio Mixer for Windows

**AudioMix** is a lightweight, real-time digital audio mixer for Windows inspired by SteelSeries GG Sonar. Split your games, voice chat, music/browsers, system sounds, and microphone into independent channels — each with its own volume fader, 10-band EQ, spatial audio, auto-leveling, and noise cancellation — without the bloat.

---

## Contents

1. [Quick Start (2-Minute Setup)](#1-quick-start-2-minute-setup)
2. [Main Mixer Console & Channel Strips](#2-main-mixer-console--channel-strips)
3. [Routing Apps & Smart Auto-Routing](#3-routing-apps--smart-auto-routing)
4. [Per-Channel Sound Effects & 10-Band EQ](#4-per-channel-sound-effects--10-band-eq)
5. [Microphone Tools, AI Noise Removal & Loopback Test](#5-microphone-tools-ai-noise-removal--loopback-test)
6. [Master Bus, ChatMix & Streamer Mode](#6-master-bus-chatmix--streamer-mode)
7. [Game Bar HUD, Mini Widget, Hotkeys & OSD Toasts](#7-game-bar-hud-mini-widget-hotkeys--osd-toasts)
8. [Auto-Ducking, Output Switching & Audio Chimes](#8-auto-ducking-output-switching--audio-chimes)
9. [Settings, Themes, Backups & SteelSeries GG Import](#9-settings-themes-backups--steelseries-gg-import)
10. [System Tray, Updates & Shortcuts Cheat Sheet](#10-system-tray-updates--shortcuts-cheat-sheet)

---

## 1. Quick Start (2-Minute Setup)

1. **Install AudioMix:** Download and run the latest `AudioMix_x.x.x_x64-setup.exe` from **GitHub Releases**. The installer sets up AudioMix, the lightweight virtual speaker driver, and optional auto-start on Windows login — and automatically preserves all existing settings on upgrades.
2. **Pick your listening device:** At the top of any playback strip (`GAME`, `CHAT`, `MEDIA`, `AUX`) — or in **Settings → Audio Devices** — pick your headphones or speakers.
3. **Turn on Native Virtual Speakers (Recommended):** Open **Settings → Virtual Speakers** and click **Enable Native Virtual Speakers**. AudioMix creates four playback-only virtual speakers (`AudioMix - Game`, `Chat`, `Media`, `Aux`) so every channel gets live real-time EQ, Bass Boost, Spatial Audio, Auto-Leveler, and Compression.
4. **Route your apps:** AudioMix automatically routes most games (`GAME`), browsers & music players (`MEDIA`), and voice apps (`CHAT`). To move any app manually, just **drag its pill** onto the channel you want.

---

## 2. Main Mixer Console & Channel Strips

AudioMix gives you **five independent channels** plus a **Master Bus**:

| Channel | Best Used For |
| :--- | :--- |
| **GAME** | PC games, Steam, Epic, Riot, Battle.net, Xbox apps |
| **CHAT** | Discord voice calls, TeamSpeak, Zoom, Teams |
| **MEDIA** | Firefox, Chrome, Spotify, YouTube Music, VLC |
| **AUX** | Windows System Sounds, notification chimes, alerts |
| **MIC** | Your physical microphone (with AI noise removal & voice EQ) |

### Controls on Every Strip
- **Device Dropdown & Link Toggle (`🔗`):** Pick where that channel plays. When **Linked (`🔗`)**, changing any playback channel updates `GAME`, `CHAT`, `MEDIA`, and `AUX` together. Unlink to send individual channels to different speakers/headphones.
- **DSP Status Chips:** Small lit badges (`DFNET3` / `RNNOISE`, `GATE`, `EQ`, `DE-ESS`, `BASS`, `WIDE`, `SPATIAL`, `AGC`, `COMP`, `LIM`) show at a glance which effects are active.
- **Volume Fader (`-60 dB` to `+12 dB`):** Smooth volume slider with a `0.0 dB` neutral detent at 75%. **Scroll wheel** to fine-tune; **double-click** to reset to `0.0 dB`. Automatically switches to compact horizontal sliders on smaller windows.
- **Live Stereo VU Meter:** Real-time left/right level meter with peak-hold ticks and clip indicator.
- **Stereo Pan (`L — R`):** Shift audio left or right (double-click to re-center).
- **Mute & Solo:** Silence a channel (`MUTE`), or press **`SOLO`** to temporarily listen to only the soloed channel(s).

---

## 3. Routing Apps & Smart Auto-Routing

- **Drag & Drop:** Any running app playing audio appears in **`Apps to be routed`** (bottom right) or inside its assigned channel's **Apps** tray. Drag pills between channels or click **`×`** to unassign an app.
- **Smart Auto-Routing:** Under **Settings → App Routing**, AudioMix automatically assigns newly launched apps by category — **Games → `GAME`**, **Browsers & Music → `MEDIA`**, **Voice Apps → `CHAT`**. Toggle any category on/off, and if you manually unassign an app, AudioMix remembers and won't move it back.
- **Automatic Discord Split:** AudioMix automatically separates Discord into two pills:
  - **`Discord (Voice)` → `CHAT`** (your friends' voices)
  - **`Discord (Videos & Pings)` → `MEDIA`** (embedded clips, soundboard, and UI notification pings — so Discord pings never trigger Voice Auto-Ducking!)
- **Per-App Volume Trim & Mute:** Open **Settings → App Routing** to fine-tune individual apps sharing the same channel (for example, turn Firefox down to `60%` while keeping Spotify at `100%` on `MEDIA`) without changing the whole channel fader.
- **Hide Noisy Background Apps:** Click the eye icon on any unassigned app pill to hide it from the console tray (restore anytime in **Settings → App Routing**).
- **Self-Healing Routing:** If Windows reconnects a speaker or restarts an app on the wrong virtual device, AudioMix detects the drift and moves it back onto its assigned channel automatically.

---

## 4. Per-Channel Sound Effects & 10-Band EQ

Click any channel strip to edit its real-time effects in the bottom rack. Audio flows cleanly in this order:

`Input Gain → AI Denoise (DeepFilterNet3 / RNNoise on Mic) → Noise Gate → 10-Band EQ → De-Esser / Tone & Space → Spatial Audio → Auto-Leveler (AGC) → Compressor → Brickwall Limiter`

### Interactive 10-Band Parametric EQ
- **Drag nodes** on the graph left/right to change frequency and up/down to boost or cut gain; **scroll wheel** over a node to widen or tighten its curve (`Q`).
- **Pro EQ Preset Library (`Presets ▾`):** Click **Presets** in the EQ bar to search and load **12 tuned curves** onto just the selected channel — including *FPS Footsteps*, *CS2 Competitive*, *Valorant Tactical*, *Warzone / BR*, *RPG / Open World*, *Broadcast / Podcast Mic*, *Warm Radio Voice*, *Crisp Discord Comms*, *Headset Mic Fix*, *Cinema Bass*, *Music V-Shape*, and *Flat Reference*.
- **`A / B` Compare:** Flip between your current EQ and a second curve (or flat `0 dB`) with one click to hear the exact difference.
- **`RTA` Spectrum Overlay:** Displays a live real-time frequency graph behind your EQ curve so you can see where footsteps, bass rumble, or harsh highs sit.

### Per-Channel Enhancements & Dynamics
- **Noise Gate:** Automatically quiets background noise (like keyboard typing or fans) when you stop talking.
- **Tone & Space (`GAME` / `CHAT` / `MEDIA` / `AUX`):** Clean **Bass Boost** (`+0` to `+12 dB`) and **Stereo Width** (`0%` mono to `200%` wide).
- **Headphone Spatial Audio (`GAME` / `CHAT` / `MEDIA` / `AUX`, OFF by default):** Optional per-channel virtual headphone stage with 3 modes — **FPS Wide** (keeps sub-bass tight while expanding out-of-head directional cues), **Crossfeed** (natural nearfield speaker blend that reduces headphone fatigue), and **Cinema** (spacious virtual room stage) — plus **Immersion** and **Distance** sliders. Bit-exact zero-cost bypass when OFF.
- **Auto-Leveler / AGC (OFF by default):** Smoothly keeps quiet and loud voices on `CHAT` (or inconsistent YouTube videos on `MEDIA`) at an even target volume while automatically freezing during silence so background room noise is never boosted.
- **Compressor & Lookahead Brickwall Limiter:** Keeps sudden loud spikes controlled and stops EQ boosts from ever clipping or distorting.

---

## 5. Microphone Tools, AI Noise Removal & Loopback Test

Select the **`MIC`** strip for dedicated voice tools:

- **DeepFilterNet3 & RNNoise AI Noise Suppression:** Choose between **DeepFilterNet3 (Studio AI)** (default, off-thread pure-Rust neural model with studio post-filter for strong video, music, fan, keyboard, and room noise removal) and **RNNoise (Fast)** (ultra-low 10 ms latency, lowest CPU), with an adjustable `0–100%` suppression slider.
- **Split-Band De-Esser:** Smooths harsh "S" and "T" sounds without making your voice sound muffled.
- **Live 5-Second Mic Loopback Test (`TEST`):** Available on both the **Mic strip** and the **Mic Tools** panel. Click it, talk for up to 5 seconds, and AudioMix loops your **exact processed voice** (`DeepFilterNet3/RNNoise + Gate + EQ + De-Esser + AGC + Compressor`) into your headphones so you can dial in your mic before joining Discord or going live.
- **Mic Calibration Check (`Run Mic Check (5s)`):** Measures your speech volume, loudness (`LUFS`), noise floor, and clipping over 5 seconds, then gives a plain-English verdict (*Optimal*, *Too Quiet*, *Too Hot*, *Noisy Background*) with 1-click **Auto-Fix** buttons.
- **Headphone Sidetone (`MON`) & Dedicated Sidetone Slider:** Toggle **`MON`** to hear yourself live in your headphones, and adjust your headphone monitoring loudness with the **Sidetone (`MON`) Level** slider without changing how loud you sound to Discord or OBS.
- **Hardware Mic Mute & SteelSeries Alias LED Sync:** Muting `MIC` in AudioMix, the HUD, the tray, or via hotkey mutes Windows' hardware microphone directly — and on **SteelSeries Alias** mics, syncs the physical touch-mute red **"X"** LED in both directions.

---

## 6. Master Bus, ChatMix & Streamer Mode

- **ChatMix Crossfader (`GAME ← 50/50 → CHAT`):** Slide left to focus on game audio (quieting voice chat), or slide right to focus on friends (quieting the game) without moving either channel's fader.
- **Master Volume & Keyboard Volume Sync:** Your keyboard's **`Vol+` / `Vol-` / `Mute`** keys and volume wheel stay synced in both directions with AudioMix's Master Bus across all channels — plus a live **`LUFS`** loudness meter right in the Master header.
- **Dual-Mix Streamer Mode (`Streamer` button in Top Bar):** Splits every channel and the Master Bus into **Personal (`PERS`)** for your headphones and **Stream (`STRM`)** for OBS/capture, so you can mute music for stream or turn your game louder in your headset without messing up your viewers' mix.

---

## 7. Game Bar HUD, Mini Widget, Hotkeys & OSD Toasts

- **Game Bar HUD (`Ctrl+Alt+M` default):** Press your HUD hotkey from any full-screen/borderless game or app to pop open a translucent frosted-glass mixer overlay with all 5 channels, active app pills, VU meters, ChatMix, Master Volume, and 1-click Output Switch. Press **`Esc`**, click outside, or press the hotkey again to dismiss.
- **Pinned Mini Widget (`Mini` button or `Pin` inside HUD):** Floats a compact, draggable, semi-transparent mixer right over your game with an adjustable opacity slider (`20%–88%`).
- **Custom In-Game Global Hotkeys (**Settings → Controls & HUD**):** Click any slot and press any key combo (`F1–F24`, `Ctrl`/`Alt`/`Shift`/`Win` combos, Numpad keys, navigation keys) to bind:
  - **Game Bar HUD**
  - **Mic Mute Toggle**
  - **Master Mute Toggle**
  - **ChatMix → More Game** / **More Chat**
  - **Output Switch (`A ↔ B`)**
- **Push-to-Mute / Push-to-Talk (**Settings → Controls & HUD**):** Hold any keyboard key (`CapsLock`, `RightCtrl`, `V`, `Pause`, etc.) or mouse side button (`Mouse4`, `Mouse5`, `Mouse3`) to temporarily mute or unmute your mic, with an adjustable `0–800 ms` release tail so your last syllable never cuts off.
- **Click-Through Hotkey OSD Toasts:** A tiny, non-intrusive corner pill flashes over games whenever a hotkey, Push-to-Talk, output switch, or profile fires — click-through so it **never blocks mouse clicks or steals game focus**. Pick any corner, adjust duration, or turn it off in **Settings → Controls & HUD**.

---

## 8. Auto-Ducking, Output Switching & Audio Chimes

- **1-Click Output Switcher (`A ↔ B`):** Pin two favorite playback devices (like Headphones and Monitor Speakers) in **Settings → Audio Devices**. Click the device pill in the Top Bar, HUD, Mini Widget, or tap your hotkey to flip between them instantly.
- **Auto-Ducking (Voice Priority):** Toggle **Ducking** in the Top Bar to gently lower `MEDIA` (and optionally `GAME`) whenever someone speaks on `CHAT` or `MIC`. Configure threshold, reduction depth, release tail, and a built-in **Ping Filter** (ignores brief notification blips) in **Settings → Controls & HUD**.
- **Synthesized Audio Chimes:** Optional soft audio blips played **only in your headphones** (never heard on Stream Mix / OBS) when toggling Mic Mute, Push-to-Talk, Output Switch, ChatMix, or Profiles. Adjust volume, choose which events chime, or toggle off in **Settings → Controls & HUD**.

---

## 9. Settings, Themes, Backups & SteelSeries GG Import

Click **`Settings`** in the Top Bar to open the **AudioMix Control Center** (7 tabs):

1. **App Routing** — Smart Auto-Routing rules, search/filter running apps, Per-App Trim & Mute sliders, and Hidden Apps restore.
2. **Audio Devices** — Personal & Stream outputs, 1-click `A ↔ B` switcher pins, channel output linking, and microphone selection.
3. **Virtual Speakers** — Enable/disable the 4 built-in Native Virtual Speakers (or use external virtual cables).
4. **Controls & HUD** — Interactive Hotkey Recorder, Push-to-Mute/Talk, Click-Through OSD Toasts, Audio Chimes, and Auto-Ducking.
5. **Appearance** — **30 built-in themes** (*Midnight Studio*, *Pitch Black OLED*, *Synthwave Neon*, *Vintage Analog*, *Broadcast Emerald*, *Crimson Tactical*, *Arctic Nord*, *Velvet Dracula*, *Sakura Dusk*, *Abyssal Deep*, *Matte Titanium*, *Phosphor Matrix*, *Tokyo Night*, *Solar Flare*, *Cobalt Pro*, *Moss & Copper*, *Mocha Pastel*, *Obsidian & Gold*, *Stealth Carbon*, *Hyper Violet*, *Rose Gold Noir*, *Arctic Mint*, *Espresso Bronze*, *Phantom Silver*, *Jade Noir*, *Scarlet Carbon*, *Sapphire Velvet*, *Champagne Slate*, *Aurora Glass*, *Studio Light*) plus **custom UI accent and per-channel colors**.
6. **System & Import** — Launch on Windows boot, **SteelSeries GG Sonar Importer** (read-only import of your active Sonar setup or 400+ built-in Sonar game/voice presets), **Full Settings Backup & Restore** (`.json`), and optional **Test Signal Generator** (`440 Hz`, `Pink Noise`, `Chord`).
7. **About & Docs** — Live **Check for Updates** with 1-click in-app upgrading, GitHub Releases link, and the full searchable **AudioMix Documentation** built right into the app.

### Where Your Files Are Saved
- Your live session and custom presets are stored automatically in `%APPDATA%\AudioMix\` and are always kept safe across updates.
- Exported presets and full backups save to your **Downloads** folder with a 1-click **Show in File Explorer** button.

---

## 10. System Tray, Updates & Shortcuts Cheat Sheet

- **Runs Silently in the Tray:** Closing AudioMix minimizes it to the Windows system tray (using minimal background CPU so games stay smooth). Right-click the tray icon to **Open AudioMix**, **Mute/Unmute Mic** (the tray icon shows a crimson mute badge whenever muted), **Switch Output Device**, **Switch Preset**, or **Quit AudioMix** (cleanly restores your physical speakers and open mic).
- **1-Click In-App Updates:** Open **Settings → About & Docs → Check for Updates** to download and install new releases in place with a single progress bar and automatic relaunch.

### Handy Controls Cheat Sheet
| Action | Control |
| :--- | :--- |
| Toggle Game Bar HUD from any game | `Ctrl + Alt + M` (customizable) |
| Fine-tune any fader, pan, trim, ChatMix, or gain | **Scroll wheel** over slider |
| Reset any fader, pan, trim, ChatMix, or gain to default | **Double-click** slider |
| Adjust EQ band width (`Q`) | **Scroll wheel** over EQ node |
| Route an app to a channel | **Drag app pill** into channel |
| Close Settings or Game Bar HUD | **`Esc`** |
| Adjust Master Volume from anywhere | Keyboard **`Vol+` / `Vol-` / `Mute`** |

### Under the Hood
AudioMix separates its **real-time Rust audio engine** from the desktop UI so window rendering never causes clicks or dropouts. The real-time audio path uses zero heap allocations, zero blocking locks, high-priority Windows Pro Audio scheduling, bit-exact 48 kHz pass-through with smooth cubic resampling for mismatched devices, and automatic UI sleep when minimized to the tray.
