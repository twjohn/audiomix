use serde::{Deserialize, Serialize};

pub const NUM_CHANNELS: usize = 5;
pub const NUM_EQ_BANDS: usize = 10;
pub const PRESET_SCHEMA_VERSION: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChannelId {
    Game = 0,
    Chat = 1,
    Media = 2,
    Aux = 3,
    Mic = 4,
}

impl ChannelId {
    pub const ALL: [ChannelId; NUM_CHANNELS] = [
        ChannelId::Game,
        ChannelId::Chat,
        ChannelId::Media,
        ChannelId::Aux,
        ChannelId::Mic,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn label(self) -> &'static str {
        match self {
            ChannelId::Game => "Game",
            ChannelId::Chat => "Chat",
            ChannelId::Media => "Media",
            ChannelId::Aux => "Aux",
            ChannelId::Mic => "Mic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BusId {
    Personal = 0,
    Stream = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterType {
    HighPass,
    LowShelf,
    Peaking,
    HighShelf,
    LowPass,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EqBandConfig {
    pub enabled: bool,
    pub filter_type: FilterType,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BiquadCoeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl BiquadCoeffs {
    pub const BYPASS: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GateConfig {
    pub enabled: bool,
    pub threshold_db: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub release_ms: f32,
    pub range_db: f32,
}

impl Default for GateConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -42.0,
            attack_ms: 2.0,
            hold_ms: 45.0,
            release_ms: 140.0,
            range_db: -60.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CompressorConfig {
    pub enabled: bool,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
}

impl Default for CompressorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -18.0,
            ratio: 3.5,
            attack_ms: 8.0,
            release_ms: 120.0,
            makeup_db: 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LimiterConfig {
    pub enabled: bool,
    pub ceiling_db: f32,
    pub release_ms: f32,
}

impl Default for LimiterConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            ceiling_db: -0.5,
            release_ms: 60.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DenoiseEngine {
    Rnnoise,
    #[default]
    DeepFilterNet,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DenoiseConfig {
    pub enabled: bool,
    /// Suppression amount: 0.0 (transparent) to 1.0 (maximum AI suppression)
    pub strength: f32,
    #[serde(default)]
    pub engine: DenoiseEngine,
}

impl Default for DenoiseConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            strength: 0.85,
            engine: DenoiseEngine::DeepFilterNet,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ChannelEnhancerConfig {
    pub deesser_enabled: bool,
    /// 0.0..=1.0 sibilance suppression intensity (Mic)
    pub deesser_amount: f32,
    /// 0.0..=12.0 dB low-shelf bass enhancer (85 Hz)
    pub bass_boost_db: f32,
    /// 0.0 (mono) .. 1.0 (natural) .. 2.0 (wide stereo)
    pub stereo_width: f32,
}

impl Default for ChannelEnhancerConfig {
    fn default() -> Self {
        Self {
            deesser_enabled: false,
            deesser_amount: 0.45,
            bass_boost_db: 0.0,
            stereo_width: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AutoLevelerConfig {
    pub enabled: bool,
    /// Target RMS loudness in dBFS (e.g. -18.0 dBFS)
    pub target_db: f32,
    /// Maximum upward boost ceiling in dB (0.0..=18.0 dB)
    pub max_boost_db: f32,
}

impl Default for AutoLevelerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            target_db: -18.0,
            max_boost_db: 12.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialMode {
    StudioCrossfeed,
    #[default]
    FpsWideStage,
    Cinema,
}

fn default_spatial_immersion() -> f32 {
    0.55
}

fn default_spatial_distance() -> f32 {
    0.35
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpatialConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub mode: SpatialMode,
    /// Spatial width / crossfeed intensity (0.0..=1.0)
    #[serde(default = "default_spatial_immersion")]
    pub immersion: f32,
    /// Virtual speaker/room distance & early-reflection bloom (0.0..=1.0)
    #[serde(default = "default_spatial_distance")]
    pub distance: f32,
}

impl Default for SpatialConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: SpatialMode::FpsWideStage,
            immersion: default_spatial_immersion(),
            distance: default_spatial_distance(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChimeKind {
    MuteOn,
    MuteOff,
    Switch,
    Profile,
    Tick,
}

fn default_chime_volume() -> f32 {
    0.35
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ChimeConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 0.0..=1.0 cue volume multiplier
    #[serde(default = "default_chime_volume")]
    pub volume: f32,
    #[serde(default = "default_true")]
    pub on_mic_mute: bool,
    #[serde(default = "default_true")]
    pub on_output_switch: bool,
    #[serde(default = "default_true")]
    pub on_profile_change: bool,
}

impl Default for ChimeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: default_chime_volume(),
            on_mic_mute: true,
            on_output_switch: true,
            on_profile_change: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsdPosition {
    #[default]
    TopRight,
    TopLeft,
    TopCenter,
    BottomRight,
    BottomLeft,
}

fn default_osd_duration_ms() -> u32 {
    1800
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct OsdConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub position: OsdPosition,
    #[serde(default = "default_osd_duration_ms")]
    pub duration_ms: u32,
}

impl Default for OsdConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            position: OsdPosition::TopRight,
            duration_ms: default_osd_duration_ms(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MicTestAction {
    StartRecord,
    PlayLoop,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MicTestStatus {
    #[default]
    Idle,
    Recording,
    Playing,
}

fn default_sidetone_gain() -> f32 {
    0.75
}

fn default_min_trigger_ms() -> f32 {
    150.0
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DuckingConfig {
    pub enabled: bool,
    pub trigger_chat: bool,
    pub trigger_mic: bool,
    pub target_media: bool,
    pub target_game: bool,
    /// Trigger threshold in dBFS (e.g. -34.0)
    pub threshold_db: f32,
    /// Attenuation depth in dB (e.g. -10.0)
    pub reduction_db: f32,
    /// Hold + release tail in ms (e.g. 650.0)
    pub release_ms: f32,
    /// Minimum sustained signal duration in ms before ducking engages (ignores brief pings/chimes)
    #[serde(default = "default_min_trigger_ms")]
    pub min_trigger_ms: f32,
}

impl Default for DuckingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            trigger_chat: true,
            trigger_mic: true,
            target_media: true,
            target_game: false,
            threshold_db: -34.0,
            reduction_db: -10.0,
            release_ms: 650.0,
            min_trigger_ms: 150.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestSignalType {
    Off,
    Sine440,
    PinkNoise,
    Chord,
}

pub fn default_eq_bands(is_mic: bool) -> [EqBandConfig; NUM_EQ_BANDS] {
    [
        EqBandConfig {
            enabled: is_mic,
            filter_type: FilterType::HighPass,
            freq_hz: if is_mic { 80.0 } else { 31.25 },
            gain_db: 0.0,
            q: 0.707,
        },
        EqBandConfig {
            enabled: true,
            filter_type: FilterType::LowShelf,
            freq_hz: 62.0,
            gain_db: 0.0,
            q: 0.707,
        },
        EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 125.0,
            gain_db: 0.0,
            q: 0.707,
        },
        EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 250.0,
            gain_db: 0.0,
            q: 1.0,
        },
        EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 500.0,
            gain_db: 0.0,
            q: 1.0,
        },
        EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 1000.0,
            gain_db: 0.0,
            q: 1.0,
        },
        EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 2000.0,
            gain_db: 0.0,
            q: 1.2,
        },
        EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 4000.0,
            gain_db: 0.0,
            q: 1.2,
        },
        EqBandConfig {
            enabled: true,
            filter_type: FilterType::Peaking,
            freq_hz: 8000.0,
            gain_db: 0.0,
            q: 0.707,
        },
        EqBandConfig {
            enabled: true,
            filter_type: FilterType::HighShelf,
            freq_hz: 16000.0,
            gain_db: 0.0,
            q: 0.707,
        },
    ]
}

/// Custom deserializer allowing legacy 5-band presets to cleanly expand into 10-band arrays.
fn deserialize_eq_bands<'de, D>(deserializer: D) -> Result<[EqBandConfig; NUM_EQ_BANDS], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let vec = Vec::<EqBandConfig>::deserialize(deserializer)?;
    let mut out = default_eq_bands(false);
    for (i, band) in vec.into_iter().take(NUM_EQ_BANDS).enumerate() {
        out[i] = band;
    }
    Ok(out)
}

/// Custom deserializer for the optional inactive EQ A/B slot.
fn deserialize_opt_eq_bands<'de, D>(
    deserializer: D,
) -> Result<Option<[EqBandConfig; NUM_EQ_BANDS]>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt = Option::<Vec<EqBandConfig>>::deserialize(deserializer)?;
    Ok(opt.map(|vec| {
        let mut out = default_eq_bands(false);
        for (i, band) in vec.into_iter().take(NUM_EQ_BANDS).enumerate() {
            out[i] = band;
        }
        out
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EqAbSlot {
    #[default]
    A,
    B,
}

impl EqAbSlot {
    pub fn toggled(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelState {
    pub id: ChannelId,
    pub input_gain_db: f32,
    pub denoise: DenoiseConfig,
    pub gate: GateConfig,
    pub eq_enabled: bool,
    #[serde(deserialize_with = "deserialize_eq_bands")]
    pub eq_bands: [EqBandConfig; NUM_EQ_BANDS],
    #[serde(default)]
    pub eq_ab_slot: EqAbSlot,
    #[serde(default, deserialize_with = "deserialize_opt_eq_bands")]
    pub eq_bands_alt: Option<[EqBandConfig; NUM_EQ_BANDS]>,
    #[serde(default)]
    pub enhancer: ChannelEnhancerConfig,
    #[serde(default)]
    pub spatial: SpatialConfig,
    #[serde(default)]
    pub leveler: AutoLevelerConfig,
    pub compressor: CompressorConfig,
    pub limiter: LimiterConfig,
    /// Fader position 0.0..=1.0 (0.0 = -inf mute, 0.75 = 0 dB, 1.0 = +12 dB)
    pub personal_fader: f32,
    pub personal_mute: bool,
    pub stream_fader: f32,
    pub stream_mute: bool,
    /// -1.0 (full left) to +1.0 (full right)
    pub pan: f32,
    pub solo: bool,
    pub test_signal: TestSignalType,
    pub input_device: Option<String>,
    #[serde(default)]
    pub output_device: Option<String>,
}

impl ChannelState {
    pub fn default_for(id: ChannelId) -> Self {
        let is_mic = id == ChannelId::Mic;
        Self {
            id,
            input_gain_db: 0.0,
            denoise: DenoiseConfig {
                enabled: is_mic,
                strength: 0.85,
                engine: DenoiseEngine::DeepFilterNet,
            },
            gate: GateConfig {
                enabled: is_mic,
                threshold_db: -42.0,
                attack_ms: 2.0,
                hold_ms: 50.0,
                release_ms: 140.0,
                range_db: -60.0,
            },
            eq_enabled: true,
            eq_bands: default_eq_bands(is_mic),
            eq_ab_slot: EqAbSlot::A,
            eq_bands_alt: None,
            enhancer: ChannelEnhancerConfig::default(),
            spatial: SpatialConfig::default(),
            leveler: AutoLevelerConfig::default(),
            compressor: CompressorConfig {
                enabled: is_mic,
                threshold_db: -18.0,
                ratio: 3.0,
                attack_ms: 8.0,
                release_ms: 120.0,
                makeup_db: 2.0,
            },
            limiter: LimiterConfig::default(),
            personal_fader: 0.75,
            personal_mute: is_mic, // Avoid mic self-monitoring feedback by default
            stream_fader: 0.75,
            stream_mute: false,
            pan: 0.0,
            solo: false,
            test_signal: TestSignalType::Off,
            input_device: None,
            output_device: None,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_overlay_hotkey() -> String {
    "Ctrl+Alt+M".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRouteEntry {
    pub process_name: String,
    pub channel: ChannelId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppTrimEntry {
    pub process_name: String,
    /// Relative per-app trim multiplier 0.0..=1.0 (1.0 = full channel level)
    pub volume: f32,
    #[serde(default)]
    pub muted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct HotkeyBindings {
    #[serde(default)]
    pub mic_mute: String,
    #[serde(default)]
    pub master_mute: String,
    #[serde(default)]
    pub chatmix_game: String,
    #[serde(default)]
    pub chatmix_chat: String,
    #[serde(default)]
    pub output_switch: String,
}

fn default_ptt_release_ms() -> u32 {
    150
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PushToMode {
    #[default]
    Off,
    PushToMute,
    PushToTalk,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PushToConfig {
    #[serde(default)]
    pub mode: PushToMode,
    /// Hold trigger key or mouse button (e.g. "Mouse4", "Mouse5", "CapsLock", "Pause", "V", "RightCtrl").
    #[serde(default)]
    pub key: String,
    /// Extra hold tail in milliseconds after releasing the key (0..=1000 ms, default 150 ms).
    #[serde(default = "default_ptt_release_ms")]
    pub release_delay_ms: u32,
}

impl Default for PushToConfig {
    fn default() -> Self {
        Self {
            mode: PushToMode::Off,
            key: String::new(),
            release_delay_ms: default_ptt_release_ms(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutoRouteConfig {
    /// Master switch for automatic routing of newly launched unassigned playback apps.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Auto-route games (Steam, Epic, Battle.net, Riot, XboxGames, GOG, EA, Ubisoft, etc.) -> GAME.
    #[serde(default = "default_true")]
    pub auto_games: bool,
    /// Auto-route browsers & music/media players -> MEDIA.
    #[serde(default = "default_true")]
    pub auto_media: bool,
    /// Auto-route voice & comms apps (TeamSpeak, Zoom, Teams, Slack, Mumble, etc.) -> CHAT.
    #[serde(default = "default_true")]
    pub auto_chat: bool,
}

impl Default for AutoRouteConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_games: true,
            auto_media: true,
            auto_chat: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MixerPreset {
    pub schema_version: u32,
    pub name: String,
    pub streamer_mode: bool,
    /// When true, changing any playback channel's output device updates Game/Chat/Media/Aux together.
    #[serde(default = "default_true")]
    pub link_output_devices: bool,
    /// -1.0 = full Game (Chat attenuated), 0.0 = balanced, +1.0 = full Chat (Game attenuated)
    pub chatmix: f32,
    pub personal_master_fader: f32,
    pub personal_master_mute: bool,
    pub stream_master_fader: f32,
    pub stream_master_mute: bool,
    pub personal_output_device: Option<String>,
    pub stream_output_device: Option<String>,
    pub channels: [ChannelState; NUM_CHANNELS],
    #[serde(default)]
    pub app_routes: Vec<AppRouteEntry>,
    /// Process names hidden from the "Apps to be routed" tray (case-insensitive).
    #[serde(default)]
    pub hidden_apps: Vec<String>,
    /// Whether the built-in DSP Test Signal Generator dropdown is shown on channel headers.
    #[serde(default)]
    pub show_test_gen: bool,
    /// Auto-Ducking (Voice Priority) configuration.
    #[serde(default)]
    pub ducking: DuckingConfig,
    /// Sonar-style Virtual DSP Mode: routes Windows apps into installed virtual audio cable(s)
    /// so AudioMix's real-time Rust DSP chain (10-band EQ, Bass Boost, Width, Compressor, Limiter)
    /// processes live playback audio before outputting to your physical speakers/headset.
    #[serde(default)]
    pub virtual_dsp_mode: bool,
    /// Built-in AudioMix Native Virtual Speakers (4 playback-only USB/IP UAC1 speakers:
    /// `AudioMix - Game / Chat / Media / Aux`) streaming PCM directly into AudioMix's RT DSP engine.
    #[serde(default)]
    pub native_virtual_speakers: bool,
    /// Per-playback-channel virtual render sink name (Game/Chat/Media/Aux) when `virtual_dsp_mode` is active.
    #[serde(default)]
    pub channel_virtual_sinks: [Option<String>; 4],
    /// Global Windows shortcut to pop open/hide the compact Quick-Mixer Overlay from any app (e.g. "Ctrl+Alt+M").
    #[serde(default = "default_overlay_hotkey")]
    pub overlay_hotkey: String,
    /// Per-app relative volume trim (0.0..=1.0) and mute within a channel.
    #[serde(default)]
    pub app_trims: Vec<AppTrimEntry>,
    /// Favorite physical playback output A for 1-click switching (e.g. Headphones).
    #[serde(default)]
    pub quick_output_a: Option<String>,
    /// Favorite physical playback output B for 1-click switching (e.g. Speakers).
    #[serde(default)]
    pub quick_output_b: Option<String>,
    /// Extra global system-wide hotkeys for in-game control (Mic Mute, Master Mute, ChatMix, Output A/B).
    #[serde(default)]
    pub extra_hotkeys: HotkeyBindings,
    /// Smart auto-routing rules for newly detected unassigned playback apps.
    #[serde(default)]
    pub auto_route: AutoRouteConfig,
    /// Process names manually unassigned by the user so Auto-Route won't re-assign them automatically.
    #[serde(default)]
    pub auto_route_ignored: Vec<String>,
    /// Global Push-to-Mute / Push-to-Talk microphone hold key configuration.
    #[serde(default)]
    pub push_to: PushToConfig,
    /// Click-through corner OSD toast notification settings for global hotkeys.
    #[serde(default)]
    pub osd: OsdConfig,
    /// Synthesized RT audio cues for mute/switch/profile feedback.
    #[serde(default)]
    pub chimes: ChimeConfig,
    /// Dedicated headphone sidetone (MON) volume slider for Mic (0.0..=1.0 fader scale, 0.75 = 0 dB).
    #[serde(default = "default_sidetone_gain")]
    pub mic_sidetone_gain: f32,
}

impl Default for MixerPreset {
    fn default() -> Self {
        Self {
            schema_version: PRESET_SCHEMA_VERSION,
            name: "Studio Default".to_string(),
            streamer_mode: true,
            link_output_devices: true,
            chatmix: 0.0,
            personal_master_fader: 0.75,
            personal_master_mute: false,
            stream_master_fader: 0.75,
            stream_master_mute: false,
            personal_output_device: None,
            stream_output_device: None,
            channels: [
                ChannelState::default_for(ChannelId::Game),
                ChannelState::default_for(ChannelId::Chat),
                ChannelState::default_for(ChannelId::Media),
                ChannelState::default_for(ChannelId::Aux),
                ChannelState::default_for(ChannelId::Mic),
            ],
            app_routes: vec![
                AppRouteEntry {
                    process_name: "Discord (Voice)".to_string(),
                    channel: ChannelId::Chat,
                },
                AppRouteEntry {
                    process_name: "Discord (Media)".to_string(),
                    channel: ChannelId::Media,
                },
                AppRouteEntry {
                    process_name: "Spotify.exe".to_string(),
                    channel: ChannelId::Media,
                },
                AppRouteEntry {
                    process_name: "chrome.exe".to_string(),
                    channel: ChannelId::Media,
                },
                AppRouteEntry {
                    process_name: "firefox.exe".to_string(),
                    channel: ChannelId::Media,
                },
                AppRouteEntry {
                    process_name: "System Sounds".to_string(),
                    channel: ChannelId::Aux,
                },
            ],
            hidden_apps: Vec::new(),
            show_test_gen: false,
            ducking: DuckingConfig::default(),
            virtual_dsp_mode: false,
            native_virtual_speakers: false,
            channel_virtual_sinks: [None, None, None, None],
            overlay_hotkey: default_overlay_hotkey(),
            app_trims: Vec::new(),
            quick_output_a: None,
            quick_output_b: None,
            extra_hotkeys: HotkeyBindings::default(),
            auto_route: AutoRouteConfig::default(),
            auto_route_ignored: Vec::new(),
            push_to: PushToConfig::default(),
            osd: OsdConfig::default(),
            chimes: ChimeConfig::default(),
            mic_sidetone_gain: default_sidetone_gain(),
        }
    }
}

/// Strictly `Copy` message enum sent over lock-free SPSC ring buffer from UI/control thread to RT audio thread.
/// Contains ZERO heap-allocated types (`String`, `Vec`, `Box`).
#[derive(Debug, Clone, Copy)]
pub enum EngineCommand {
    SetInputGain {
        ch: ChannelId,
        db: f32,
    },
    SetBusFader {
        ch: ChannelId,
        bus: BusId,
        fader: f32,
    },
    SetBusMute {
        ch: ChannelId,
        bus: BusId,
        muted: bool,
    },
    SetPan {
        ch: ChannelId,
        pan: f32,
    },
    SetSolo {
        ch: ChannelId,
        solo: bool,
    },
    SetMasterFader {
        bus: BusId,
        fader: f32,
    },
    SetMasterMute {
        bus: BusId,
        muted: bool,
    },
    SetChatMix {
        value: f32,
    },
    SetStreamerMode {
        enabled: bool,
    },
    SetEqEnabled {
        ch: ChannelId,
        enabled: bool,
    },
    SetEqBand {
        ch: ChannelId,
        band: usize,
        enabled: bool,
        coeffs: BiquadCoeffs,
    },
    SetGate {
        ch: ChannelId,
        config: GateConfig,
    },
    SetCompressor {
        ch: ChannelId,
        config: CompressorConfig,
    },
    SetLimiter {
        ch: ChannelId,
        config: LimiterConfig,
    },
    SetDenoise {
        ch: ChannelId,
        config: DenoiseConfig,
    },
    SetTestSignal {
        ch: ChannelId,
        signal: TestSignalType,
    },
    SetSelectedChannel {
        ch: ChannelId,
    },
    SetEnhancer {
        ch: ChannelId,
        config: ChannelEnhancerConfig,
    },
    SetSpatial {
        ch: ChannelId,
        config: SpatialConfig,
    },
    SetLeveler {
        ch: ChannelId,
        config: AutoLevelerConfig,
    },
    SetDuckingGain {
        media_gain: f32,
        game_gain: f32,
    },
    PlayChime {
        kind: ChimeKind,
        volume: f32,
    },
    MicTest(MicTestAction),
    SetMicSidetoneGain {
        gain: f32,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ChannelMeter {
    pub peak_l_db: f32,
    pub peak_r_db: f32,
    pub rms_l_db: f32,
    pub rms_r_db: f32,
    pub gain_reduction_db: f32,
    #[serde(default)]
    pub leveler_gain_db: f32,
    pub gate_open: bool,
    pub clipping: bool,
}

impl Default for ChannelMeter {
    fn default() -> Self {
        Self {
            peak_l_db: -96.0,
            peak_r_db: -96.0,
            rms_l_db: -96.0,
            rms_r_db: -96.0,
            gain_reduction_db: 0.0,
            leveler_gain_db: 0.0,
            gate_open: true,
            clipping: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MeterFrame {
    pub channels: [ChannelMeter; NUM_CHANNELS],
    pub personal_master: ChannelMeter,
    pub stream_master: ChannelMeter,
    pub master_lufs: f32,
    pub mic_lufs: f32,
    pub ducking_active: bool,
    pub ducking_db: f32,
    #[serde(default)]
    pub mic_test_status: MicTestStatus,
    #[serde(default)]
    pub mic_test_progress: f32,
    pub callback_load_pct: f32,
    pub xrun_count: u64,
    pub sample_rate: u32,
    pub buffer_frames: u32,
}

impl Default for MeterFrame {
    fn default() -> Self {
        Self {
            channels: [ChannelMeter::default(); NUM_CHANNELS],
            personal_master: ChannelMeter::default(),
            stream_master: ChannelMeter::default(),
            master_lufs: -96.0,
            mic_lufs: -96.0,
            ducking_active: false,
            ducking_db: 0.0,
            mic_test_status: MicTestStatus::Idle,
            mic_test_progress: 0.0,
            callback_load_pct: 0.0,
            xrun_count: 0,
            sample_rate: 48_000,
            buffer_frames: 128,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eq_ab_slot_defaults_and_toggles() {
        let ch = ChannelState::default_for(ChannelId::Game);
        assert_eq!(ch.eq_ab_slot, EqAbSlot::A);
        assert!(ch.eq_bands_alt.is_none());
        assert_eq!(ch.eq_ab_slot.toggled(), EqAbSlot::B);
        assert_eq!(ch.eq_ab_slot.toggled().toggled(), EqAbSlot::A);
    }
}
