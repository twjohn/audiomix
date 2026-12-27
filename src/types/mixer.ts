export type ChannelId = "game" | "chat" | "media" | "aux" | "mic";
export type BusId = "personal" | "stream";
export type FilterType =
  | "high_pass"
  | "low_shelf"
  | "peaking"
  | "high_shelf"
  | "low_pass";
export type TestSignalType = "off" | "sine440" | "pink_noise" | "chord";

export interface EqBandConfig {
  enabled: boolean;
  filter_type: FilterType;
  freq_hz: number;
  gain_db: number;
  q: number;
}

export interface GateConfig {
  enabled: boolean;
  threshold_db: number;
  attack_ms: number;
  hold_ms: number;
  release_ms: number;
  range_db: number;
}

export interface CompressorConfig {
  enabled: boolean;
  threshold_db: number;
  ratio: number;
  attack_ms: number;
  release_ms: number;
  makeup_db: number;
}

export interface LimiterConfig {
  enabled: boolean;
  ceiling_db: number;
  release_ms: number;
}

export type DenoiseEngine = "deep_filter_net" | "rnnoise";

export interface DenoiseConfig {
  enabled: boolean;
  strength: number;
  engine?: DenoiseEngine;
}

export interface ChannelEnhancerConfig {
  deesser_enabled: boolean;
  deesser_amount: number;
  bass_boost_db: number;
  stereo_width: number;
}

export interface AutoLevelerConfig {
  enabled: boolean;
  target_db: number;
  max_boost_db: number;
}

export type SpatialMode = "studio_crossfeed" | "fps_wide_stage" | "cinema";

export interface SpatialConfig {
  enabled: boolean;
  mode: SpatialMode;
  immersion: number;
  distance: number;
}

export type ChimeKind = "mute_on" | "mute_off" | "switch" | "profile" | "tick";

export interface ChimeConfig {
  enabled: boolean;
  volume: number;
  on_mic_mute: boolean;
  on_output_switch: boolean;
  on_profile_change: boolean;
}

export type OsdPosition =
  | "top_right"
  | "top_left"
  | "top_center"
  | "bottom_right"
  | "bottom_left";

export interface OsdConfig {
  enabled: boolean;
  position: OsdPosition;
  duration_ms: number;
}

export type MicTestAction = "start_record" | "play_loop" | "stop";
export type MicTestStatus = "idle" | "recording" | "playing";

export interface DuckingConfig {
  enabled: boolean;
  trigger_chat: boolean;
  trigger_mic: boolean;
  target_media: boolean;
  target_game: boolean;
  threshold_db: number;
  reduction_db: number;
  release_ms: number;
  min_trigger_ms: number;
}

export interface FullBackupImportResult {
  preset: MixerPreset;
  restored_presets_count: number;
  frontend_prefs: {
    theme?: string;
    custom_colors?: {
      accent?: string | null;
      channels?: Partial<Record<ChannelId, string>>;
    };
  };
}

export type EqAbSlot = "a" | "b";

export interface ChannelState {
  id: ChannelId;
  input_gain_db: number;
  denoise: DenoiseConfig;
  gate: GateConfig;
  eq_enabled: boolean;
  eq_bands: EqBandConfig[];
  eq_ab_slot?: EqAbSlot;
  eq_bands_alt?: EqBandConfig[] | null;
  enhancer: ChannelEnhancerConfig;
  spatial: SpatialConfig;
  leveler: AutoLevelerConfig;
  compressor: CompressorConfig;
  limiter: LimiterConfig;
  personal_fader: number;
  personal_mute: boolean;
  stream_fader: number;
  stream_mute: boolean;
  pan: number;
  solo: boolean;
  test_signal: TestSignalType;
  input_device: string | null;
  output_device: string | null;
}

export interface AppRouteEntry {
  process_name: string;
  channel: ChannelId;
}

export interface AppTrimEntry {
  process_name: string;
  volume: number;
  muted: boolean;
}

export type ExtraHotkeyAction =
  | "mic_mute"
  | "master_mute"
  | "chatmix_game"
  | "chatmix_chat"
  | "output_switch";

export interface HotkeyBindings {
  mic_mute: string;
  master_mute: string;
  chatmix_game: string;
  chatmix_chat: string;
  output_switch: string;
}

export interface AutoRouteConfig {
  enabled: boolean;
  auto_games: boolean;
  auto_media: boolean;
  auto_chat: boolean;
}

export type PushToMode = "off" | "push_to_mute" | "push_to_talk";

export interface PushToConfig {
  mode: PushToMode;
  key: string;
  release_delay_ms: number;
}

export interface UpdateCheckResult {
  status: "up_to_date" | "update_available" | "private_or_unavailable";
  current_version: string;
  latest_version: string | null;
  release_notes: string | null;
  download_url: string | null;
  asset_name: string | null;
  release_url: string;
  message: string;
}

export interface MixerPreset {
  schema_version: number;
  name: string;
  streamer_mode: boolean;
  link_output_devices: boolean;
  chatmix: number;
  personal_master_fader: number;
  personal_master_mute: boolean;
  stream_master_fader: number;
  stream_master_mute: boolean;
  personal_output_device: string | null;
  stream_output_device: string | null;
  channels: ChannelState[];
  app_routes: AppRouteEntry[];
  hidden_apps: string[];
  show_test_gen: boolean;
  ducking: DuckingConfig;
  virtual_dsp_mode: boolean;
  native_virtual_speakers: boolean;
  channel_virtual_sinks: (string | null)[];
  overlay_hotkey: string;
  app_trims: AppTrimEntry[];
  quick_output_a: string | null;
  quick_output_b: string | null;
  extra_hotkeys: HotkeyBindings;
  auto_route: AutoRouteConfig;
  auto_route_ignored: string[];
  push_to: PushToConfig;
  osd: OsdConfig;
  chimes: ChimeConfig;
  mic_sidetone_gain: number;
}

export interface ChannelMeter {
  peak_l_db: number;
  peak_r_db: number;
  rms_l_db: number;
  rms_r_db: number;
  gain_reduction_db: number;
  leveler_gain_db: number;
  gate_open: boolean;
  clipping: boolean;
}

export interface MeterFrame {
  channels: ChannelMeter[];
  personal_master: ChannelMeter;
  stream_master: ChannelMeter;
  master_lufs: number;
  mic_lufs: number;
  ducking_active: boolean;
  ducking_db: number;
  mic_test_status: MicTestStatus;
  mic_test_progress: number;
  callback_load_pct: number;
  xrun_count: number;
  sample_rate: number;
  buffer_frames: number;
}

export interface AudioDeviceInfo {
  name: string;
  is_default: boolean;
  is_virtual: boolean;
  sample_rate: number;
  channels: number;
}

export interface VirtualCablePair {
  label: string;
  render_name: string;
  capture_name: string;
}

export interface NativeVirtualStatus {
  usbip_installed: boolean;
  usbip_path: string | null;
  is_elevated: boolean;
  downloaded_installer_path: string | null;
  audiomix_exe_path: string | null;
  releases_url: string;
  server_running: boolean;
  server_port: number;
  attached_mask: boolean[];
  last_error: string | null;
}

export interface AudioDeviceList {
  inputs: AudioDeviceInfo[];
  outputs: AudioDeviceInfo[];
  virtual_cables: VirtualCablePair[];
  native_virtual: NativeVirtualStatus;
  engine_sample_rate: number;
  active_personal_output: string | null;
  active_stream_output: string | null;
  stream_healthy: boolean;
}

export type SessionKind = "playback" | "capture";

export interface AppAudioSession {
  pid: number;
  process_name: string;
  display_name: string;
  kind: SessionKind;
  is_active: boolean;
  volume: number;
  muted: boolean;
  trim_volume: number;
  trim_muted: boolean;
  peak: number;
  assigned_channel: ChannelId | null;
}

export interface HardwareMicStatus {
  device_name: string;
  muted: boolean;
  available: boolean;
}

export interface PresetSummary {
  name: string;
  is_factory: boolean;
  schema_version: number;
}

export interface SonarChannelPreview {
  channel: ChannelId;
  sonar_preset_name: string;
  classic_volume_pct: number;
  classic_muted: boolean;
  stream_volume_pct: number;
  stream_muted: boolean;
  eq_enabled: boolean;
  active_eq_bands: number;
  denoise_enabled: boolean;
  denoise_pct: number;
  gate_enabled: boolean;
  compressor_enabled: boolean;
}

export interface SonarPreview {
  db_path: string;
  found: boolean;
  mode: string;
  personal_output_device: string | null;
  mic_input_device: string | null;
  master_volume_pct: number;
  master_muted: boolean;
  channels: SonarChannelPreview[];
  total_library_presets: number;
}

export interface SonarImportOptions {
  db_path: string | null;
  import_dsp: boolean;
  import_volumes: boolean;
  import_devices: boolean;
  save_as_preset: boolean;
  preset_name: string | null;
}

export interface SonarConfigSummary {
  id: string;
  name: string;
  channel: ChannelId;
  is_favorite: boolean;
  is_selected: boolean;
}

export const CHANNEL_META: Record<
  ChannelId,
  { label: string; color: string; glow: string; subtitle: string }
> = {
  game: {
    label: "GAME",
    color: "#22d3ee",
    glow: "rgba(34, 211, 238, 0.35)",
    subtitle: "Virtual Game Sink",
  },
  chat: {
    label: "CHAT",
    color: "#a78bfa",
    glow: "rgba(167, 139, 250, 0.35)",
    subtitle: "Voice & Comms",
  },
  media: {
    label: "MEDIA",
    color: "#34d399",
    glow: "rgba(52, 211, 153, 0.35)",
    subtitle: "Music & Browser",
  },
  aux: {
    label: "AUX",
    color: "#fbbf24",
    glow: "rgba(251, 191, 36, 0.35)",
    subtitle: "Alerts & Capture",
  },
  mic: {
    label: "MIC",
    color: "#fb7185",
    glow: "rgba(251, 113, 133, 0.35)",
    subtitle: "RNNoise + Voice DSP",
  },
};

export const CHANNEL_ORDER: ChannelId[] = ["game", "chat", "media", "aux", "mic"];

export function faderToDb(pos: number): number {
  const p = Math.max(0, Math.min(1, pos));
  if (p <= 0.0005) return -Infinity;
  if (p <= 0.75) {
    const norm = p / 0.75;
    return -60.0 * (1.0 - Math.pow(norm, 0.55));
  }
  const norm = (p - 0.75) / 0.25;
  return 12.0 * norm;
}

export function formatDb(db: number): string {
  if (!Number.isFinite(db) || db <= -90) return "-∞ dB";
  const sign = db > 0.05 ? "+" : "";
  return `${sign}${db.toFixed(1)} dB`;
}

export function chatMixAttenuationDb(chatmix: number): {
  gameDb: number;
  chatDb: number;
} {
  const c = Math.max(-1, Math.min(1, chatmix));
  const gameDb =
    c > 0
      ? 1 - c <= 0.001
        ? -Infinity
        : -48.0 * (1.0 - Math.pow(1 - c, 0.6))
      : 0;
  const chatDb =
    c < 0
      ? 1 + c <= 0.001
        ? -Infinity
        : -48.0 * (1.0 - Math.pow(1 + c, 0.6))
      : 0;
  return { gameDb, chatDb };
}

export function emptyMeter(): ChannelMeter {
  return {
    peak_l_db: -96,
    peak_r_db: -96,
    rms_l_db: -96,
    rms_r_db: -96,
    gain_reduction_db: 0,
    leveler_gain_db: 0,
    gate_open: true,
    clipping: false,
  };
}

export function formatLufs(lufs: number): string {
  if (!Number.isFinite(lufs) || lufs <= -69.5) return "-∞ LUFS";
  return `${lufs.toFixed(1)} LUFS`;
}

/** Formats a Windows audio endpoint name into a concise label for Top Bar & HUD quick-switch pills. */
export function shortDeviceLabel(name: string | null, maxLen = 16): string {
  if (!name) return "A ↔ B";
  const trimmed = name.trim();
  const parenIdx = trimmed.indexOf("(");
  const closeIdx = trimmed.lastIndexOf(")");
  let base = trimmed;
  if (parenIdx > 0 && closeIdx > parenIdx) {
    const prefix = trimmed.slice(0, parenIdx).trim();
    const inside = trimmed.slice(parenIdx + 1, closeIdx).trim();
    const genericPrefix =
      /^(speakers?|headphones?|headset(\s+earphone)?|earphones?|line\s*out|digital\s*audio(\s*\(s\/pdif\))?|output|audio)$/i.test(
        prefix
      );
    base = genericPrefix ? inside : prefix;
  }
  base = base
    .replace(/High Definition Audio/i, "")
    .replace(/\s+/g, " ")
    .trim();
  const finalLabel = base || trimmed;
  return finalLabel.length > maxLen
    ? `${finalLabel.slice(0, maxLen - 1)}…`
    : finalLabel;
}

export function emptyMeterFrame(): MeterFrame {
  return {
    channels: [
      emptyMeter(),
      emptyMeter(),
      emptyMeter(),
      emptyMeter(),
      emptyMeter(),
    ],
    personal_master: emptyMeter(),
    stream_master: emptyMeter(),
    master_lufs: -96,
    mic_lufs: -96,
    ducking_active: false,
    ducking_db: 0,
    mic_test_status: "idle",
    mic_test_progress: 0,
    callback_load_pct: 0,
    xrun_count: 0,
    sample_rate: 48000,
    buffer_frames: 128,
  };
}
