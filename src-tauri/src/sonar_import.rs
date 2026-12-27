use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use audio_engine::dsp::smoother::linear_to_fader;
use audio_engine::protocol::{
    default_eq_bands, ChannelId, ChannelState, CompressorConfig, DenoiseConfig, EqBandConfig,
    FilterType, GateConfig, MixerPreset, NUM_CHANNELS, NUM_EQ_BANDS, PRESET_SCHEMA_VERSION,
};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// SteelSeries GG Sonar VAD integer IDs observed in `database.db` (`selected_config` & `configs`).
pub fn vad_to_channel(vad: i64) -> Option<ChannelId> {
    match vad {
        1 => Some(ChannelId::Game),
        2 => Some(ChannelId::Chat),
        3 => Some(ChannelId::Mic),
        4 => Some(ChannelId::Media),
        5 => Some(ChannelId::Aux),
        _ => None,
    }
}

pub fn channel_to_vad(ch: ChannelId) -> i64 {
    match ch {
        ChannelId::Game => 1,
        ChannelId::Chat => 2,
        ChannelId::Mic => 3,
        ChannelId::Media => 4,
        ChannelId::Aux => 5,
    }
}

pub fn default_sonar_db_path() -> PathBuf {
    let program_data =
        std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    PathBuf::from(program_data)
        .join("SteelSeries")
        .join("GG")
        .join("apps")
        .join("sonar")
        .join("db")
        .join("database.db")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SonarChannelPreview {
    pub channel: ChannelId,
    pub sonar_preset_name: String,
    pub classic_volume_pct: u32,
    pub classic_muted: bool,
    pub stream_volume_pct: u32,
    pub stream_muted: bool,
    pub eq_enabled: bool,
    pub active_eq_bands: usize,
    pub denoise_enabled: bool,
    pub denoise_pct: u32,
    pub gate_enabled: bool,
    pub compressor_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SonarPreview {
    pub db_path: String,
    pub found: bool,
    pub mode: String,
    pub personal_output_device: Option<String>,
    pub mic_input_device: Option<String>,
    pub master_volume_pct: u32,
    pub master_muted: bool,
    pub channels: Vec<SonarChannelPreview>,
    pub total_library_presets: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SonarImportOptions {
    pub db_path: Option<String>,
    pub import_dsp: bool,
    pub import_volumes: bool,
    pub import_devices: bool,
    pub save_as_preset: bool,
    pub preset_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SonarConfigSummary {
    pub id: String,
    pub name: String,
    pub channel: ChannelId,
    pub is_favorite: bool,
    pub is_selected: bool,
}

/// Safely open SteelSeries GG Sonar's SQLite DB strictly read-only.
/// Falls back to a temporary snapshot copy if SteelSeries GG holds a WAL lock.
struct ReadonlySonarDb {
    conn: Option<Connection>,
    temp_copy: Option<PathBuf>,
}

impl ReadonlySonarDb {
    fn conn(&self) -> &Connection {
        self.conn
            .as_ref()
            .expect("ReadonlySonarDb connection is open until Drop")
    }

    fn open(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Err(format!(
                "SteelSeries GG Sonar database not found at {}",
                path.display()
            ));
        }

        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        if let Ok(conn) = Connection::open_with_flags(path, flags) {
            if conn.prepare("SELECT key FROM key_value LIMIT 1").is_ok() {
                return Ok(Self {
                    conn: Some(conn),
                    temp_copy: None,
                });
            }
        }

        // Snapshot copy fallback when Sonar service holds an active WAL/SHM lock.
        // Also copy sibling -wal/-shm files so recent uncheckpointed Sonar edits are visible.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let temp_path = std::env::temp_dir().join(format!("audiomix_sonar_snap_{stamp}.db"));
        fs::copy(path, &temp_path)
            .map_err(|e| format!("Failed to read Sonar database snapshot: {e}"))?;
        for suffix in ["-wal", "-shm"] {
            let mut src_os = path.as_os_str().to_os_string();
            src_os.push(suffix);
            let src_sidecar = PathBuf::from(src_os);
            if src_sidecar.is_file() {
                let mut dst_os = temp_path.as_os_str().to_os_string();
                dst_os.push(suffix);
                let _ = fs::copy(&src_sidecar, PathBuf::from(dst_os));
            }
        }
        let conn = Connection::open_with_flags(&temp_path, flags)
            .map_err(|e| format!("Failed to open Sonar SQLite snapshot: {e}"))?;
        Ok(Self {
            conn: Some(conn),
            temp_copy: Some(temp_path),
        })
    }

    fn read_key_values(&self) -> Result<HashMap<String, String>, String> {
        let mut stmt = self
            .conn()
            .prepare("SELECT key, value FROM key_value")
            .map_err(|e| format!("Failed to query Sonar key_value table: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                let k: String = row.get(0)?;
                let v: String = row.get(1)?;
                Ok((k, v))
            })
            .map_err(|e| format!("Failed to read Sonar key_value rows: {e}"))?;

        let mut map = HashMap::new();
        for item in rows.flatten() {
            map.insert(item.0, item.1);
        }
        Ok(map)
    }

    fn read_selected_configs(&self) -> Result<HashMap<ChannelId, (String, Value)>, String> {
        let mut stmt = self
            .conn()
            .prepare(
                "SELECT s.vad, c.name, c.data
                 FROM selected_config s
                 JOIN configs c ON s.config_id = c.id",
            )
            .map_err(|e| format!("Failed to query Sonar selected_config: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                let vad: i64 = row.get(0)?;
                let name: String = row.get(1)?;
                let data: String = row.get(2)?;
                Ok((vad, name, data))
            })
            .map_err(|e| format!("Failed to iterate Sonar selected_config: {e}"))?;

        let mut out = HashMap::new();
        for item in rows.flatten() {
            if let Some(ch) = vad_to_channel(item.0) {
                if let Ok(json) = serde_json::from_str::<Value>(&item.2) {
                    out.insert(ch, (item.1, json));
                }
            }
        }
        Ok(out)
    }

    fn count_configs(&self) -> usize {
        self.conn()
            .query_row("SELECT COUNT(*) FROM configs", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0)
            .max(0) as usize
    }
}

impl Drop for ReadonlySonarDb {
    fn drop(&mut self) {
        // Close SQLite connection BEFORE deleting snapshot files so Windows doesn't reject
        // fs::remove_file with ERROR_SHARING_VIOLATION.
        self.conn.take();
        if let Some(p) = &self.temp_copy {
            let _ = fs::remove_file(p);
            for suffix in ["-wal", "-shm"] {
                let mut os = p.as_os_str().to_os_string();
                os.push(suffix);
                let _ = fs::remove_file(PathBuf::from(os));
            }
        }
    }
}

fn parse_bool(kv: &HashMap<String, String>, key: &str, default: bool) -> bool {
    kv.get(key)
        .map(|v| v.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(default)
}

fn parse_f32(kv: &HashMap<String, String>, key: &str, default: f32) -> f32 {
    kv.get(key)
        .and_then(|v| v.trim().parse::<f32>().ok())
        .unwrap_or(default)
}

fn parse_non_empty(kv: &HashMap<String, String>, key: &str) -> Option<String> {
    kv.get(key)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn map_sonar_filter_type(raw: &str) -> FilterType {
    match raw {
        "highPass" | "high_pass" => FilterType::HighPass,
        "lowPass" | "low_pass" => FilterType::LowPass,
        "lowShelving" | "lowShelf" | "low_shelf" => FilterType::LowShelf,
        "highShelving" | "highShelf" | "high_shelf" => FilterType::HighShelf,
        _ => FilterType::Peaking,
    }
}

/// Apply a single Sonar `configs.data` JSON object onto an AudioMix `ChannelState`.
pub fn apply_sonar_dsp_json(target: &mut ChannelState, data: &Value) {
    let global_enabled = data
        .get("globalEnableState")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    // 1. General Gain (dB)
    if let Some(gain) = data.get("generalGain").and_then(|v| v.as_f64()) {
        target.input_gain_db = (gain as f32).clamp(-24.0, 24.0);
    }

    // 2. 10-Band Parametric EQ (`filter1`..`filter10`)
    if let Some(eq_obj) = data.get("parametricEQ") {
        let eq_on = eq_obj
            .get("enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        target.eq_enabled = global_enabled && eq_on;

        let mut bands = default_eq_bands(target.id == ChannelId::Mic);
        for i in 0..NUM_EQ_BANDS {
            let key = format!("filter{}", i + 1);
            if let Some(f) = eq_obj.get(&key) {
                let enabled = f.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                let freq_hz = f
                    .get("frequency")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(bands[i].freq_hz as f64) as f32;
                let gain_db = f
                    .get("gain")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32;
                let q = f
                    .get("qFactor")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.707) as f32;
                let ftype = f
                    .get("type")
                    .and_then(|v| v.as_str())
                    .map(map_sonar_filter_type)
                    .unwrap_or(FilterType::Peaking);

                bands[i] = EqBandConfig {
                    enabled,
                    filter_type: ftype,
                    freq_hz: freq_hz.clamp(20.0, 18000.0),
                    gain_db: gain_db.clamp(-18.0, 18.0),
                    q: q.clamp(0.15, 18.0),
                };
            }
        }
        target.eq_bands = bands;
    }

    // 3. ClearCast AI Noise Canceling / Noise Reduction -> RNNoise (Mic)
    if target.id == ChannelId::Mic {
        let nc = data.get("noiseCancelingState");
        let nr = data.get("noiseReductionState");
        let nc_on = nc
            .and_then(|v| v.get("enabled"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let nr_on = nr
            .and_then(|v| v.get("enabled"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let strength = if nc_on {
            nc.and_then(|v| v.get("value"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.85) as f32
        } else if nr_on {
            nr.and_then(|v| v.get("value"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.6) as f32
        } else {
            target.denoise.strength
        };

        target.denoise = DenoiseConfig {
            enabled: global_enabled && (nc_on || nr_on),
            strength: strength.clamp(0.0, 1.0),
            engine: target.denoise.engine,
        };
    }

    // 4. Noise Gate (`noiseGateState` / `automaticNoiseGateState`)
    let gate_state = data.get("noiseGateState");
    let auto_gate = data.get("automaticNoiseGateState");
    let gate_on = gate_state
        .and_then(|v| v.get("enabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let auto_gate_on = auto_gate
        .and_then(|v| v.get("enabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let gate_thresh = gate_state
        .and_then(|v| v.get("value"))
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .unwrap_or(-42.0)
        .clamp(-72.0, -6.0);

    target.gate = GateConfig {
        enabled: global_enabled && (gate_on || auto_gate_on),
        threshold_db: if auto_gate_on && !gate_on {
            -44.0
        } else {
            gate_thresh
        },
        ..target.gate
    };

    // 5. Volume Stabilizer (Mic/Chat) or Smart Volume (Game/Media/Aux) -> Dynamics Compressor
    let vol_stab = data.get("volumeStabilizerState");
    let smart_vol = data.get("smartVolume");
    let stab_on = vol_stab
        .and_then(|v| v.get("enabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let smart_on = smart_vol
        .and_then(|v| v.get("enabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if stab_on {
        let amt = vol_stab
            .and_then(|v| v.get("value"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.35)
            .clamp(0.0, 1.0) as f32;
        target.compressor = CompressorConfig {
            enabled: global_enabled,
            threshold_db: -14.0 - amt * 20.0,
            ratio: 2.0 + amt * 4.5,
            attack_ms: 8.0,
            release_ms: 110.0,
            makeup_db: (amt * 5.0).round() * 0.5,
        };
    } else if smart_on {
        let amt = smart_vol
            .and_then(|v| v.get("volumeLevel"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0) as f32;
        target.compressor = CompressorConfig {
            enabled: global_enabled,
            threshold_db: -16.0 - amt * 18.0,
            ratio: 2.5 + amt * 4.0,
            attack_ms: 6.0,
            release_ms: 140.0,
            makeup_db: (amt * 4.0).round() * 0.5,
        };
    } else {
        target.compressor.enabled = false;
    }
}

fn sonar_channel_volumes(
    kv: &HashMap<String, String>,
    ch: ChannelId,
    is_stream_mode: bool,
) -> (f32, bool, f32, bool) {
    let (classic_v_key, classic_m_key, mon_v_key, mon_en_key, strm_v_key, strm_en_key) = match ch {
        ChannelId::Game => (
            "CLASSIC_GAME_VOLUME",
            "CLASSIC_GAME_MUTE",
            "MONITORING_STREAM_GAME_VOLUME",
            "MONITORING_STREAM_MODE_GAME_IS_ENABLED",
            "STREAMING_STREAM_GAME_VOLUME",
            "STREAMING_STREAM_MODE_GAME_IS_ENABLED",
        ),
        ChannelId::Chat => (
            "CLASSIC_CHAT_RENDER_VOLUME",
            "CLASSIC_CHAT_RENDER_MUTE",
            "MONITORING_STREAM_CHAT_RENDER_VOLUME",
            "MONITORING_STREAM_MODE_CHAT_RENDER_IS_ENABLED",
            "STREAMING_STREAM_CHAT_RENDER_VOLUME",
            "STREAMING_STREAM_MODE_CHAT_RENDER_IS_ENABLED",
        ),
        ChannelId::Media => (
            "CLASSIC_MEDIA_VOLUME",
            "CLASSIC_MEDIA_MUTE",
            "MONITORING_STREAM_MEDIA_VOLUME",
            "MONITORING_STREAM_MODE_MEDIA_IS_ENABLED",
            "STREAMING_STREAM_MEDIA_VOLUME",
            "STREAMING_STREAM_MODE_MEDIA_IS_ENABLED",
        ),
        ChannelId::Aux => (
            "CLASSIC_AUX_VOLUME",
            "CLASSIC_AUX_MUTE",
            "MONITORING_STREAM_AUX_VOLUME",
            "MONITORING_STREAM_MODE_AUX_IS_ENABLED",
            "STREAMING_STREAM_AUX_VOLUME",
            "STREAMING_STREAM_MODE_AUX_IS_ENABLED",
        ),
        ChannelId::Mic => (
            "CLASSIC_CHAT_CAPTURE_VOLUME",
            "CLASSIC_CHAT_CAPTURE_MUTE",
            "CLASSIC_CHAT_CAPTURE_VOLUME",
            "MONITORING_STREAM_MODE_CHAT_CAPTURE_IS_ENABLED",
            "CLASSIC_CHAT_CAPTURE_VOLUME",
            "STREAMING_STREAM_MODE_CHAT_CAPTURE_IS_ENABLED",
        ),
    };

    let personal_vol = if is_stream_mode {
        parse_f32(kv, mon_v_key, 1.0)
    } else {
        parse_f32(kv, classic_v_key, 1.0)
    }
    .clamp(0.0, 1.0);

    let personal_mute = if is_stream_mode {
        !parse_bool(kv, mon_en_key, ch != ChannelId::Mic)
    } else {
        parse_bool(kv, classic_m_key, ch == ChannelId::Mic)
    };

    let stream_vol = parse_f32(kv, strm_v_key, personal_vol).clamp(0.0, 1.0);
    let stream_mute = !parse_bool(kv, strm_en_key, true);

    (personal_vol, personal_mute, stream_vol, stream_mute)
}

pub fn preview_sonar_setup(custom_path: Option<&str>) -> Result<SonarPreview, String> {
    let path = custom_path
        .map(PathBuf::from)
        .unwrap_or_else(default_sonar_db_path);
    let db = ReadonlySonarDb::open(&path)?;
    let kv = db.read_key_values()?;
    let selected = db.read_selected_configs()?;
    let total_library_presets = db.count_configs();

    let mode = kv
        .get("MODE")
        .cloned()
        .unwrap_or_else(|| "Classic".to_string());
    let is_stream_mode = mode.eq_ignore_ascii_case("stream");

    let out_path_is_line = kv
        .get("DEVICE_OUT_PATH")
        .map(|s| s.eq_ignore_ascii_case("LineOut"))
        .unwrap_or(false);
    let master_vol = if out_path_is_line {
        parse_f32(&kv, "LINE_OUT_VOLUME", 1.0)
    } else {
        parse_f32(&kv, "HEADPHONE_OUT_VOLUME", 1.0)
    }
    .clamp(0.0, 1.0);
    let master_muted = if out_path_is_line {
        parse_bool(&kv, "LINE_OUT_MUTE", false)
    } else {
        parse_bool(&kv, "HEADPHONE_OUT_MUTE", false)
    };

    let personal_output_device = parse_non_empty(&kv, "LAST_SELECTED_GAME_NAME")
        .or_else(|| parse_non_empty(&kv, "LAST_SELECTED_MEDIA_NAME"));
    let mic_input_device = parse_non_empty(&kv, "LAST_SELECTED_CHAT_CAPTURE_NAME");

    let mut channels = Vec::with_capacity(NUM_CHANNELS);
    for ch_id in ChannelId::ALL {
        let mut tmp = ChannelState::default_for(ch_id);
        let sonar_preset_name = if let Some((name, data)) = selected.get(&ch_id) {
            apply_sonar_dsp_json(&mut tmp, data);
            name.clone()
        } else {
            "Default".to_string()
        };

        let (p_vol, p_mute, s_vol, s_mute) = sonar_channel_volumes(&kv, ch_id, is_stream_mode);
        let active_eq_bands = tmp
            .eq_bands
            .iter()
            .filter(|b| b.enabled && (b.gain_db.abs() > 0.05 || matches!(b.filter_type, FilterType::HighPass | FilterType::LowPass)))
            .count();

        channels.push(SonarChannelPreview {
            channel: ch_id,
            sonar_preset_name,
            classic_volume_pct: (p_vol * 100.0).round() as u32,
            classic_muted: p_mute,
            stream_volume_pct: (s_vol * 100.0).round() as u32,
            stream_muted: s_mute,
            eq_enabled: tmp.eq_enabled,
            active_eq_bands,
            denoise_enabled: tmp.denoise.enabled,
            denoise_pct: (tmp.denoise.strength * 100.0).round() as u32,
            gate_enabled: tmp.gate.enabled,
            compressor_enabled: tmp.compressor.enabled,
        });
    }

    Ok(SonarPreview {
        db_path: path.to_string_lossy().to_string(),
        found: true,
        mode,
        personal_output_device,
        mic_input_device,
        master_volume_pct: (master_vol * 100.0).round() as u32,
        master_muted,
        channels,
        total_library_presets,
    })
}

pub fn build_imported_preset(
    current: &MixerPreset,
    options: &SonarImportOptions,
) -> Result<MixerPreset, String> {
    let path = options
        .db_path
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(default_sonar_db_path);
    let db = ReadonlySonarDb::open(&path)?;
    let kv = db.read_key_values()?;
    let selected = db.read_selected_configs()?;

    let mut next = current.clone();
    next.schema_version = PRESET_SCHEMA_VERSION;
    if let Some(name) = &options.preset_name {
        if !name.trim().is_empty() {
            next.name = name.trim().to_string();
        }
    } else {
        next.name = "SteelSeries GG Import".to_string();
    }

    let mode = kv
        .get("MODE")
        .cloned()
        .unwrap_or_else(|| "Classic".to_string());
    let is_stream_mode = mode.eq_ignore_ascii_case("stream");

    if options.import_volumes {
        next.streamer_mode = is_stream_mode;

        let out_path_is_line = kv
            .get("DEVICE_OUT_PATH")
            .map(|s| s.eq_ignore_ascii_case("LineOut"))
            .unwrap_or(false);
        let master_vol = if out_path_is_line {
            parse_f32(&kv, "LINE_OUT_VOLUME", 1.0)
        } else {
            parse_f32(&kv, "HEADPHONE_OUT_VOLUME", 1.0)
        };
        let master_muted = if out_path_is_line {
            parse_bool(&kv, "LINE_OUT_MUTE", false)
        } else {
            parse_bool(&kv, "HEADPHONE_OUT_MUTE", false)
        };
        next.personal_master_fader = linear_to_fader(master_vol);
        next.personal_master_mute = master_muted;
    }

    if options.import_devices {
        next.link_output_devices = parse_bool(&kv, "IS_RENDER_LINK_ALL_ENABLED", true);

        let game_out = parse_non_empty(&kv, "LAST_SELECTED_GAME_NAME");
        let chat_out = parse_non_empty(&kv, "LAST_SELECTED_CHAT_RENDER_NAME");
        let media_out = parse_non_empty(&kv, "LAST_SELECTED_MEDIA_NAME");
        let aux_out = parse_non_empty(&kv, "LAST_SELECTED_AUX_NAME");

        if let Some(primary) = game_out.clone().or_else(|| media_out.clone()) {
            next.personal_output_device = Some(primary);
        }
        next.channels[ChannelId::Game.index()].output_device =
            game_out.or_else(|| next.personal_output_device.clone());
        next.channels[ChannelId::Chat.index()].output_device =
            chat_out.or_else(|| next.personal_output_device.clone());
        next.channels[ChannelId::Media.index()].output_device =
            media_out.or_else(|| next.personal_output_device.clone());
        next.channels[ChannelId::Aux.index()].output_device =
            aux_out.or_else(|| next.personal_output_device.clone());

        if let Some(mic_dev) = parse_non_empty(&kv, "LAST_SELECTED_CHAT_CAPTURE_NAME") {
            next.channels[ChannelId::Mic.index()].input_device = Some(mic_dev);
        }
    }

    for ch_id in ChannelId::ALL {
        let strip = &mut next.channels[ch_id.index()];
        if options.import_dsp {
            if let Some((_, data)) = selected.get(&ch_id) {
                apply_sonar_dsp_json(strip, data);
            }
        }
        if options.import_volumes {
            let (p_vol, p_mute, s_vol, s_mute) = sonar_channel_volumes(&kv, ch_id, is_stream_mode);
            strip.personal_fader = linear_to_fader(p_vol);
            strip.personal_mute = p_mute;
            strip.stream_fader = linear_to_fader(s_vol);
            strip.stream_mute = s_mute;
        }
    }

    Ok(next)
}

pub fn list_sonar_configs_for_channel(
    channel: ChannelId,
    custom_path: Option<&str>,
) -> Result<Vec<SonarConfigSummary>, String> {
    let path = custom_path
        .map(PathBuf::from)
        .unwrap_or_else(default_sonar_db_path);
    let db = ReadonlySonarDb::open(&path)?;
    let vad = channel_to_vad(channel);

    let selected_id: Option<String> = db
        .conn()
        .query_row(
            "SELECT config_id FROM selected_config WHERE vad = ?1",
            [vad],
            |r| r.get(0),
        )
        .ok();

    let mut stmt = db
        .conn()
        .prepare(
            "SELECT id, name, is_favorite FROM configs WHERE vad = ?1 ORDER BY is_favorite DESC, name ASC",
        )
        .map_err(|e| format!("Failed to query Sonar configs: {e}"))?;

    let rows = stmt
        .query_map([vad], |row| {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let is_favorite: bool = row.get(2)?;
            Ok(SonarConfigSummary {
                is_selected: selected_id.as_deref() == Some(id.as_str()),
                id,
                name,
                channel,
                is_favorite,
            })
        })
        .map_err(|e| format!("Failed to read Sonar config rows: {e}"))?;

    Ok(rows.flatten().collect())
}

pub fn load_sonar_config_dsp(
    channel: ChannelId,
    config_id: &str,
    custom_path: Option<&str>,
) -> Result<(String, Value), String> {
    let path = custom_path
        .map(PathBuf::from)
        .unwrap_or_else(default_sonar_db_path);
    let db = ReadonlySonarDb::open(&path)?;
    let vad = channel_to_vad(channel);

    let (name, raw): (String, String) = db
        .conn()
        .query_row(
            "SELECT name, data FROM configs WHERE id = ?1 AND vad = ?2",
            rusqlite::params![config_id, vad],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("Sonar preset '{config_id}' not found: {e}"))?;

    let json: Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid Sonar preset JSON: {e}"))?;
    Ok((name, json))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sonar_preview_and_import_if_installed() {
        let db = default_sonar_db_path();
        if !db.exists() {
            return;
        }
        let preview = preview_sonar_setup(None).expect("preview_sonar_setup should succeed");
        assert!(preview.found);
        assert_eq!(preview.channels.len(), NUM_CHANNELS);
        assert!(preview.total_library_presets > 0);

        let opts = SonarImportOptions {
            db_path: None,
            import_dsp: true,
            import_volumes: true,
            import_devices: true,
            save_as_preset: false,
            preset_name: Some("Test Sonar Import".to_string()),
        };
        let imported = build_imported_preset(&MixerPreset::default(), &opts)
            .expect("build_imported_preset should succeed");
        assert_eq!(imported.name, "Test Sonar Import");
        assert_eq!(imported.channels.len(), NUM_CHANNELS);
        println!(
            "Verified live read-only Sonar import: mode={}, library_presets={}, out={:?}, mic={:?}",
            preview.mode,
            preview.total_library_presets,
            preview.personal_output_device,
            preview.mic_input_device
        );
        for ch in &preview.channels {
            println!(
                "  {} -> '{}' (vol={}%, muted={}, eq_active_bands={}, denoise={}%)",
                ch.channel.label(),
                ch.sonar_preset_name,
                ch.classic_volume_pct,
                ch.classic_muted,
                ch.active_eq_bands,
                if ch.denoise_enabled { ch.denoise_pct } else { 0 }
            );
        }
    }
}
