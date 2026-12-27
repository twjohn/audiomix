export type DocCategory =
  | "getting_started"
  | "mixing_routing"
  | "sound_eq"
  | "mic_voice"
  | "hud_hotkeys"
  | "settings_tips";

export interface DocSection {
  id: string;
  category: DocCategory;
  title: string;
  summary: string;
  points: { label: string; detail: string }[];
  tip?: string;
}

export const DOC_CATEGORIES: { id: "all" | DocCategory; label: string }[] = [
  { id: "all", label: "All Topics" },
  { id: "getting_started", label: "Getting Started" },
  { id: "mixing_routing", label: "Mixing & Routing" },
  { id: "sound_eq", label: "Sound & EQ" },
  { id: "mic_voice", label: "Mic & Voice" },
  { id: "hud_hotkeys", label: "HUD & Hotkeys" },
  { id: "settings_tips", label: "Settings & Tips" },
];

export const USER_DOCS: DocSection[] = [
  {
    id: "quick-start",
    category: "getting_started",
    title: "Quick Start & Native Virtual Speakers",
    summary:
      "AudioMix splits your PC audio into 5 independent channels (GAME, CHAT, MEDIA, AUX, and MIC) so you can control volumes and sound effects separately.",
    points: [
      {
        label: "Pick Your Headphones / Speakers",
        detail:
          "Select your listening device at the top of any playback strip or under Settings → Audio Devices.",
      },
      {
        label: "Enable Native Virtual Speakers (Recommended)",
        detail:
          "Under Settings → Virtual Speakers, turn on Native Virtual Speakers. AudioMix creates 4 playback-only virtual speakers (Game, Chat, Media, Aux) so every channel gets real-time 10-band EQ, Bass Boost, Spatial Audio, Auto-Leveler, and Compression with zero fake microphones.",
      },
      {
        label: "Clean Exit",
        detail:
          "Quitting AudioMix from the system tray automatically detaches virtual speakers, restores your physical speakers as default, and unmutes your mic if Push-to-Talk was armed.",
      },
    ],
    tip: "Closing the AudioMix window keeps it running quietly in the Windows system tray so your mix, EQ, and hotkeys stay active while gaming.",
  },
  {
    id: "channels-master",
    category: "mixing_routing",
    title: "Channel Strips, ChatMix & Streamer Mode",
    summary:
      "Control everyday volume balance from the main console without digging through Windows sound menus.",
    points: [
      {
        label: "5 Dedicated Channels",
        detail:
          "GAME for games, CHAT for Discord voice calls, MEDIA for browsers & music, AUX for Windows System Sounds & alerts, and MIC for your microphone.",
      },
      {
        label: "ChatMix Crossfader",
        detail:
          "Slide toward GAME to quiet voice chat during clutch moments, or toward CHAT to hear teammates clearly — without moving either channel's individual fader.",
      },
      {
        label: "Dual-Mix Streamer Mode",
        detail:
          "Click Streamer in the Top Bar to split every channel and the Master Bus into separate Personal (headphones) and Stream (OBS/capture) mixes.",
      },
      {
        label: "Keyboard Volume Keys Sync",
        detail:
          "Rolling your keyboard volume wheel or tapping Vol+ / Vol− / Mute stays two-way synced with AudioMix's Master Bus across all channels.",
      },
    ],
    tip: "Scroll your mouse wheel over any fader, pan slider, or ChatMix bar to fine-tune it — double-click any slider to snap back to 0.0 dB / center.",
  },
  {
    id: "app-routing",
    category: "mixing_routing",
    title: "App Routing, Smart Auto-Routing & Per-App Trim",
    summary:
      "Assign any Windows app to a channel in one drag, or let AudioMix sort newly launched apps automatically.",
    points: [
      {
        label: "Drag & Drop Routing",
        detail:
          "Drag any app pill from Apps to be routed into GAME, CHAT, MEDIA, or AUX — or click the channel buttons in Settings → App Routing.",
      },
      {
        label: "Smart Auto-Routing",
        detail:
          "Automatically sends new games to GAME, browsers & music players to MEDIA, and voice apps to CHAT. Manually unassigning an app remembers your choice so it won't be re-routed.",
      },
      {
        label: "Automatic Discord Split",
        detail:
          "Discord is automatically split into Discord (Voice) on CHAT and Discord (Videos & Pings) on MEDIA, so embedded clips and notification chimes never trigger Voice Auto-Ducking.",
      },
      {
        label: "Per-App Volume Trim & Mute",
        detail:
          "Use the inline 0–100% slider and mute button in Settings → App Routing to balance apps sharing the same channel (e.g. Firefox at 60% while Spotify stays at 100%).",
      },
      {
        label: "Self-Healing Routing",
        detail:
          "If Windows ever drops an app onto the wrong speaker after a device reconnect, AudioMix automatically moves it back to its assigned channel.",
      },
    ],
  },
  {
    id: "eq-presets",
    category: "sound_eq",
    title: "10-Band Parametric EQ & Pro Preset Library",
    summary:
      "Click any channel strip to shape its sound with a real-time 10-band equalizer, live spectrum graph, and 12 built-in pro presets.",
    points: [
      {
        label: "1-Click Pro EQ Presets",
        detail:
          "Click Presets ▾ in the EQ bar to search and apply 12 curated curves — including FPS Footsteps, CS2 Competitive, Valorant Tactical, Warzone / BR, RPG Immersion, Broadcast Mic, Warm Radio Voice, Crisp Discord Comms, Headset Mic Fix, Cinema Bass, Music V-Shape, and Flat Reference.",
      },
      {
        label: "Interactive Graph",
        detail:
          "Drag numbered nodes left/right for frequency and up/down for gain. Scroll your mouse wheel over a node to widen or tighten its bandwidth (Q).",
      },
      {
        label: "A / B Compare & Live RTA",
        detail:
          "Click A / B to flip between your edited EQ and a second curve (or flat 0 dB). Toggle RTA to view the live real-time frequency spectrum behind the EQ line.",
      },
    ],
    tip: "Loading an EQ preset only changes the currently selected channel — your other channels, routes, and devices stay untouched.",
  },
  {
    id: "spatial-agc-dynamics",
    category: "sound_eq",
    title: "Spatial Audio, Auto-Leveler (AGC) & Dynamics",
    summary:
      "Optional per-channel studio processors in the right DSP card let you widen games, even out loud/quiet voices, and prevent clipping.",
    points: [
      {
        label: "Headphone Spatial Audio (OFF by Default)",
        detail:
          "Available per playback channel with 3 modes: FPS Wide (tight centered sub-bass + wide directional stage), Crossfeed (natural nearfield speaker feel), and Cinema (spacious virtual room). Adjust Immersion & Distance, or leave OFF for bit-exact passthrough.",
      },
      {
        label: "Auto-Leveler / AGC (OFF by Default)",
        detail:
          "Smoothly balances loud and quiet teammates on CHAT or uneven YouTube videos on MEDIA toward your Target level. Freezes automatically during silence so background room noise is never boosted.",
      },
      {
        label: "Tone & Space, Compressor & Brickwall Limiter",
        detail:
          "Add punchy Bass Boost or Stereo Width, tame sudden spikes with the soft-knee Compressor, and rely on the 1.5 ms lookahead Brickwall Limiter to stop EQ boosts from distorting.",
      },
    ],
  },
  {
    id: "mic-tools",
    category: "mic_voice",
    title: "Microphone AI Noise Removal, Loopback Test & Sidetone",
    summary:
      "Tune your microphone to broadcast quality and hear your exact processed voice before jumping into Discord or stream.",
    points: [
      {
        label: "DeepFilterNet3 & RNNoise AI Suppression, Gate & De-Esser",
        detail:
          "Strip fans, keyboard clicks, background video, music, and room ambience using DeepFilterNet3 (Studio AI, default) or switch to RNNoise for ultra-low 10 ms latency, paired with the Noise Gate and split-band De-Esser.",
      },
      {
        label: "5-Second Mic Loopback Test",
        detail:
          "Click TEST on the Mic strip or Test Mic Loopback (5s) in Mic Tools and speak normally — AudioMix records 5 seconds of your fully processed chain and loops it in your headphones so you hear exactly what others hear.",
      },
      {
        label: "5-Second Mic Check Calibration",
        detail:
          "Measures your voice loudness (LUFS), peak level, noise floor, and clipping, then offers 1-click Auto-Fix Gain or AI Denoise suggestions.",
      },
      {
        label: "Dedicated Sidetone (MON) Volume",
        detail:
          "Toggle MON to hear yourself live while speaking, and adjust the Sidetone (MON) Level slider independently without changing your volume in Discord or OBS.",
      },
      {
        label: "Hardware Mic Mute & SteelSeries Alias LED",
        detail:
          "Muting MIC toggles Windows' hardware mute directly — and syncs two-way with the physical touch-mute red-X LED on SteelSeries Alias microphones.",
      },
    ],
  },
  {
    id: "hud-hotkeys-osd",
    category: "hud_hotkeys",
    title: "Game Bar HUD, Mini Widget, Hotkeys & OSD Toasts",
    summary:
      "Adjust audio mid-game without Alt-Tabbing using overlays, global hotkeys, Push-to-Talk, and click-through toast notifications.",
    points: [
      {
        label: "Game Bar HUD & Pinned Mini Widget",
        detail:
          "Press your HUD shortcut (Ctrl+Alt+M by default) from any game to summon the frosted-glass overlay. Press Esc or click outside to dismiss, or click Pin (or Mini in the Top Bar) to float a compact translucent mixer over your game.",
      },
      {
        label: "Custom Global Hotkeys",
        detail:
          "In Settings → Controls & HUD, click any hotkey box and press your desired key combo for HUD, Mic Mute, Master Mute, ChatMix nudges, or Output A ↔ B switching.",
      },
      {
        label: "Push-to-Mute & Push-to-Talk",
        detail:
          "Bind any keyboard key (CapsLock, RightCtrl, V, Pause) or mouse side button (Mouse4/Mouse5) with a 0–800 ms release delay so your last word never cuts off.",
      },
      {
        label: "Click-Through OSD Toasts & Audio Chimes",
        detail:
          "Get instant visual confirmation from a click-through corner pill (never steals game focus) and optional subtle audio chimes played only in your headphones (never sent to Stream Mix).",
      },
    ],
  },
  {
    id: "output-ducking",
    category: "hud_hotkeys",
    title: "1-Click Output Switcher & Voice Auto-Ducking",
    summary:
      "Flip between headphones and speakers in a single click, and automatically lower music when someone speaks.",
    points: [
      {
        label: "Output Switcher (A ↔ B)",
        detail:
          "Pin your two favorite playback devices under Settings → Audio Devices, then click the device pill in the Top Bar, HUD, Mini Widget, or press your hotkey to swap instantaneously.",
      },
      {
        label: "Auto-Ducking with Ping Filter",
        detail:
          "Turn on Ducking in the Top Bar to smoothly dip MEDIA (and optionally GAME) when voice activity rises on CHAT or MIC. The Ping Filter ignores brief notification chimes so only real speech triggers ducking.",
      },
    ],
  },
  {
    id: "themes-import-backups",
    category: "settings_tips",
    title: "Themes, SteelSeries GG Import, Backups & Updates",
    summary:
      "Personalize how AudioMix looks, migrate your existing Sonar profiles, and keep your setup backed up and up to date.",
    points: [
      {
        label: "30 Themes & Custom Colors",
        detail:
          "Pick from 30 built-in themes in Settings → Appearance or customize the UI accent and every channel's strip, meter, and EQ color.",
      },
      {
        label: "SteelSeries GG Sonar Importer",
        detail:
          "Open Settings → System & Import to read-only import your active Sonar setup or browse 400+ built-in Sonar game & voice EQ presets.",
      },
      {
        label: "Presets, Backups & Storage",
        detail:
          "Your live session and saved presets live in %APPDATA%\\AudioMix\\ and are preserved across upgrades. Exported presets and full backups save to your Downloads folder with a 1-click Show in File Explorer popup.",
      },
      {
        label: "1-Click In-App Updates",
        detail:
          "Click Check for Updates above to download and upgrade AudioMix in place with a single progress bar and automatic relaunch.",
      },
    ],
  },
];
