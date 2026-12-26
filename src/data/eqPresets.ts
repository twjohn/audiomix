import { ChannelId, EqBandConfig } from "../types/mixer";

export type EqPresetCategory = "gaming" | "voice" | "media";

export interface EqPresetDefinition {
  id: string;
  name: string;
  category: EqPresetCategory;
  description: string;
  bands: EqBandConfig[];
}

export const EQ_PRESET_CATEGORIES: { id: EqPresetCategory; label: string }[] = [
  { id: "gaming", label: "Gaming" },
  { id: "voice", label: "Voice & Mic" },
  { id: "media", label: "Media & Reference" },
];

export const PRO_EQ_PRESETS: EqPresetDefinition[] = [
  // ── Gaming ──────────────────────────────────────────────────────────
  {
    id: "fps_footsteps",
    name: "FPS Footsteps",
    category: "gaming",
    description: "Cuts explosion rumble & boosts 2–8 kHz footsteps and reload cues",
    bands: [
      { enabled: true, filter_type: "high_pass", freq_hz: 65, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 80, gain_db: -4.5, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 160, gain_db: -3.5, q: 0.9 },
      { enabled: true, filter_type: "peaking", freq_hz: 320, gain_db: -1.5, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 650, gain_db: 0.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 1200, gain_db: 1.5, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 2400, gain_db: 5.0, q: 1.3 },
      { enabled: true, filter_type: "peaking", freq_hz: 5200, gain_db: 4.0, q: 1.5 },
      { enabled: true, filter_type: "peaking", freq_hz: 8500, gain_db: 2.0, q: 0.9 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 14000, gain_db: -2.0, q: 0.71 },
    ],
  },
  {
    id: "cs2_competitive",
    name: "CS2 Competitive",
    category: "gaming",
    description: "Tight low-end cut with surgical 2.5 kHz & 6 kHz step/pin clarity",
    bands: [
      { enabled: true, filter_type: "high_pass", freq_hz: 70, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 90, gain_db: -5.0, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 180, gain_db: -2.5, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 380, gain_db: -1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 800, gain_db: 0.5, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 1600, gain_db: 2.5, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 2600, gain_db: 4.5, q: 1.5 },
      { enabled: true, filter_type: "peaking", freq_hz: 4500, gain_db: 2.5, q: 1.4 },
      { enabled: true, filter_type: "peaking", freq_hz: 6400, gain_db: 4.5, q: 1.6 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 12000, gain_db: -1.5, q: 0.71 },
    ],
  },
  {
    id: "valorant_tactical",
    name: "Valorant Tactical",
    category: "gaming",
    description: "Clear ability audio & crisp footsteps without harsh gunshot fatigue",
    bands: [
      { enabled: true, filter_type: "high_pass", freq_hz: 55, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 85, gain_db: -3.5, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 170, gain_db: -2.0, q: 0.9 },
      { enabled: true, filter_type: "peaking", freq_hz: 400, gain_db: -1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 900, gain_db: 1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 1800, gain_db: 3.0, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 3200, gain_db: 4.0, q: 1.4 },
      { enabled: true, filter_type: "peaking", freq_hz: 5500, gain_db: 1.5, q: 1.3 },
      { enabled: true, filter_type: "peaking", freq_hz: 8000, gain_db: -1.5, q: 1.2 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 14000, gain_db: -1.0, q: 0.71 },
    ],
  },
  {
    id: "warzone_br",
    name: "Warzone / Battle Royale",
    category: "gaming",
    description: "Tames vehicle/plane drone while lifting distant steps & glass",
    bands: [
      { enabled: true, filter_type: "high_pass", freq_hz: 75, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 100, gain_db: -5.5, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 200, gain_db: -3.5, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 450, gain_db: -1.5, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 950, gain_db: 1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 2000, gain_db: 4.5, q: 1.3 },
      { enabled: true, filter_type: "peaking", freq_hz: 3800, gain_db: 5.0, q: 1.4 },
      { enabled: true, filter_type: "peaking", freq_hz: 6200, gain_db: 3.0, q: 1.3 },
      { enabled: true, filter_type: "peaking", freq_hz: 9500, gain_db: 1.0, q: 0.9 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 15000, gain_db: -2.5, q: 0.71 },
    ],
  },
  {
    id: "rpg_immersion",
    name: "RPG / Open World",
    category: "gaming",
    description: "Warm cinematic bass & airy top end for soundtracks and ambience",
    bands: [
      { enabled: false, filter_type: "high_pass", freq_hz: 31.25, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 62, gain_db: 3.5, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 125, gain_db: 2.0, q: 0.8 },
      { enabled: true, filter_type: "peaking", freq_hz: 260, gain_db: -1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 500, gain_db: 0.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 1000, gain_db: 0.5, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 2200, gain_db: 1.5, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 4500, gain_db: 2.0, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 8500, gain_db: 2.5, q: 0.8 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 14000, gain_db: 3.0, q: 0.71 },
    ],
  },

  // ── Voice & Mic ─────────────────────────────────────────────────────
  {
    id: "broadcast_mic",
    name: "Broadcast / Podcast Mic",
    category: "voice",
    description: "80 Hz rumble cut, chest warmth, 350 Hz mud cut & crisp vocal air",
    bands: [
      { enabled: true, filter_type: "high_pass", freq_hz: 80, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 110, gain_db: 2.5, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 180, gain_db: 1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 350, gain_db: -3.0, q: 1.4 },
      { enabled: true, filter_type: "peaking", freq_hz: 650, gain_db: -1.5, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 1200, gain_db: 0.5, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 2800, gain_db: 2.5, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 4500, gain_db: 3.0, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 7500, gain_db: -1.0, q: 1.6 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 11000, gain_db: 2.5, q: 0.71 },
    ],
  },
  {
    id: "warm_radio_voice",
    name: "Warm Radio Voice",
    category: "voice",
    description: "Deep studio proximity warmth with smooth mids & silky highs",
    bands: [
      { enabled: true, filter_type: "high_pass", freq_hz: 70, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 100, gain_db: 4.5, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 160, gain_db: 2.5, q: 0.9 },
      { enabled: true, filter_type: "peaking", freq_hz: 380, gain_db: -3.5, q: 1.3 },
      { enabled: true, filter_type: "peaking", freq_hz: 750, gain_db: -2.0, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 1500, gain_db: 0.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 3200, gain_db: 2.0, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 5200, gain_db: 1.5, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 8000, gain_db: -1.5, q: 1.5 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 12000, gain_db: 1.5, q: 0.71 },
    ],
  },
  {
    id: "crisp_discord_comms",
    name: "Crisp Discord Comms",
    category: "voice",
    description: "Tight 100 Hz HPF + speech presence lift so callouts cut through chaos",
    bands: [
      { enabled: true, filter_type: "high_pass", freq_hz: 100, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 120, gain_db: -1.5, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 240, gain_db: -2.5, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 500, gain_db: -1.5, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 1000, gain_db: 1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 2000, gain_db: 3.5, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 3500, gain_db: 4.0, q: 1.3 },
      { enabled: true, filter_type: "peaking", freq_hz: 5500, gain_db: 1.5, q: 1.3 },
      { enabled: true, filter_type: "peaking", freq_hz: 8000, gain_db: -1.0, q: 1.2 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 14000, gain_db: 0.5, q: 0.71 },
    ],
  },
  {
    id: "headset_mic_clarity",
    name: "Headset Mic Fix (De-Box)",
    category: "voice",
    description: "Scoops boxy/nasal 400–900 Hz resonance common on gaming headset mics",
    bands: [
      { enabled: true, filter_type: "high_pass", freq_hz: 90, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 130, gain_db: 2.0, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 250, gain_db: -1.5, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 480, gain_db: -4.0, q: 1.5 },
      { enabled: true, filter_type: "peaking", freq_hz: 850, gain_db: -3.0, q: 1.4 },
      { enabled: true, filter_type: "peaking", freq_hz: 1600, gain_db: 1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 3000, gain_db: 3.0, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 5000, gain_db: 2.5, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 8500, gain_db: 1.5, q: 0.9 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 12000, gain_db: 3.0, q: 0.71 },
    ],
  },

  // ── Media & Reference ───────────────────────────────────────────────
  {
    id: "cinema_bass",
    name: "Cinema & Movie Bass",
    category: "media",
    description: "Deep sub-bass impact, clear center dialogue & crisp theater sparkle",
    bands: [
      { enabled: false, filter_type: "high_pass", freq_hz: 31.25, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 55, gain_db: 5.0, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 110, gain_db: 2.5, q: 0.8 },
      { enabled: true, filter_type: "peaking", freq_hz: 260, gain_db: -2.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 500, gain_db: -1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 1400, gain_db: 1.5, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 2800, gain_db: 2.5, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 5000, gain_db: 1.5, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 9000, gain_db: 2.0, q: 0.8 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 15000, gain_db: 2.5, q: 0.71 },
    ],
  },
  {
    id: "music_v_shape",
    name: "Music V-Shape (Punchy)",
    category: "media",
    description: "Energetic sub-bass lift & airy treble sheen for EDM, pop, and rock",
    bands: [
      { enabled: false, filter_type: "high_pass", freq_hz: 31.25, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 62, gain_db: 4.5, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 125, gain_db: 2.5, q: 0.8 },
      { enabled: true, filter_type: "peaking", freq_hz: 300, gain_db: -1.5, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 650, gain_db: -2.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 1200, gain_db: -1.0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 2500, gain_db: 1.0, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 5000, gain_db: 2.5, q: 1.1 },
      { enabled: true, filter_type: "peaking", freq_hz: 9000, gain_db: 3.5, q: 0.8 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 15000, gain_db: 4.0, q: 0.71 },
    ],
  },
  {
    id: "flat_reference",
    name: "Flat Reference (0 dB)",
    category: "media",
    description: "Clean neutral 0.0 dB curve across all 10 bands",
    bands: [
      { enabled: false, filter_type: "high_pass", freq_hz: 31.25, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "low_shelf", freq_hz: 62, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 125, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "peaking", freq_hz: 250, gain_db: 0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 500, gain_db: 0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 1000, gain_db: 0, q: 1.0 },
      { enabled: true, filter_type: "peaking", freq_hz: 2000, gain_db: 0, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 4000, gain_db: 0, q: 1.2 },
      { enabled: true, filter_type: "peaking", freq_hz: 8000, gain_db: 0, q: 0.71 },
      { enabled: true, filter_type: "high_shelf", freq_hz: 16000, gain_db: 0, q: 0.71 },
    ],
  },
];

export function orderedCategoriesForChannel(channelId: ChannelId): EqPresetCategory[] {
  if (channelId === "mic" || channelId === "chat") {
    return ["voice", "gaming", "media"];
  }
  if (channelId === "media" || channelId === "aux") {
    return ["media", "gaming", "voice"];
  }
  return ["gaming", "media", "voice"];
}
