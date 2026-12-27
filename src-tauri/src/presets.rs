use std::fs;
use std::path::PathBuf;

use audio_engine::factory_presets;
use audio_engine::protocol::{AppRouteEntry, ChannelId, MixerPreset, PRESET_SCHEMA_VERSION};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetSummary {
    pub name: String,
    pub is_factory: bool,
    pub schema_version: u32,
}

fn presets_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("AudioMix").join("presets");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn is_windows_reserved_name(s: &str) -> bool {
    let upper = s.trim().to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "custom_preset".to_string()
    } else if is_windows_reserved_name(trimmed) || trimmed.eq_ignore_ascii_case("_last_session") {
        format!("preset_{trimmed}")
    } else {
        trimmed.to_string()
    }
}

fn is_last_session_file(path: &std::path::Path) -> bool {
    path.file_name().and_then(|n| n.to_str()) == Some("_last_session.json")
}

pub fn list_all_presets() -> Vec<PresetSummary> {
    let mut out: Vec<PresetSummary> = factory_presets()
        .into_iter()
        .map(|p| PresetSummary {
            name: p.name,
            is_factory: true,
            schema_version: p.schema_version,
        })
        .collect();

    let dir = presets_dir();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if is_last_session_file(&path) {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(raw) = fs::read_to_string(&path) {
                    if let Ok(preset) = serde_json::from_str::<MixerPreset>(&raw) {
                        if !out.iter().any(|s| s.name.eq_ignore_ascii_case(&preset.name)) {
                            out.push(PresetSummary {
                                name: preset.name,
                                is_factory: false,
                                schema_version: preset.schema_version,
                            });
                        }
                    }
                }
            }
        }
    }

    out
}

pub fn load_preset_by_name(name: &str) -> Result<MixerPreset, String> {
    for fp in factory_presets() {
        if fp.name.eq_ignore_ascii_case(name) {
            return Ok(fp);
        }
    }

    let dir = presets_dir();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if is_last_session_file(&path) {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(raw) = fs::read_to_string(&path) {
                    if let Ok(preset) = serde_json::from_str::<MixerPreset>(&raw) {
                        if preset.name.eq_ignore_ascii_case(name) {
                            return Ok(preset);
                        }
                    }
                }
            }
        }
    }

    Err(format!("Preset '{name}' not found"))
}

pub fn save_user_preset(mut preset: MixerPreset) -> Result<PresetSummary, String> {
    let trimmed_name = preset.name.trim().to_string();
    if trimmed_name.is_empty() {
        return Err("Preset name cannot be empty.".to_string());
    }
    if trimmed_name.eq_ignore_ascii_case("_last_session") {
        return Err("'_last_session' is reserved for internal session storage.".to_string());
    }
    if factory_presets()
        .iter()
        .any(|p| p.name.eq_ignore_ascii_case(&trimmed_name))
    {
        return Err(format!(
            "'{trimmed_name}' is a built-in factory preset name. Choose a different name."
        ));
    }
    preset.name = trimmed_name;
    preset.schema_version = PRESET_SCHEMA_VERSION;
    let file_name = format!("{}.json", sanitize_filename(&preset.name));
    let path = presets_dir().join(file_name);
    let json = serde_json::to_string_pretty(&preset)
        .map_err(|e| format!("Failed to serialize preset: {e}"))?;
    write_file_atomic(&path, &json)
        .map_err(|e| format!("Failed to write preset file: {e}"))?;

    Ok(PresetSummary {
        name: preset.name,
        is_factory: false,
        schema_version: preset.schema_version,
    })
}

pub fn delete_user_preset(name: &str) -> Result<(), String> {
    if factory_presets()
        .iter()
        .any(|p| p.name.eq_ignore_ascii_case(name))
    {
        return Err("Factory presets cannot be deleted".to_string());
    }

    let dir = presets_dir();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if is_last_session_file(&path) {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(raw) = fs::read_to_string(&path) {
                    if let Ok(preset) = serde_json::from_str::<MixerPreset>(&raw) {
                        if preset.name.eq_ignore_ascii_case(name) {
                            fs::remove_file(&path)
                                .map_err(|e| format!("Failed to delete preset: {e}"))?;
                            return Ok(());
                        }
                    }
                }
            }
        }
    }

    Err(format!("Preset '{name}' not found"))
}

pub fn has_saved_session() -> bool {
    presets_dir().join("_last_session.json").is_file()
}

pub fn load_last_session() -> MixerPreset {
    let path = presets_dir().join("_last_session.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut preset) = serde_json::from_str::<MixerPreset>(&raw) {
            // Schema v3 migration: route Windows System Sounds to AUX by default once
            let mut migrated = false;
            if preset.schema_version < 3 {
                if !preset
                    .app_routes
                    .iter()
                    .any(|r| r.process_name.eq_ignore_ascii_case("System Sounds"))
                {
                    preset.app_routes.push(AppRouteEntry {
                        process_name: "System Sounds".to_string(),
                        channel: ChannelId::Aux,
                    });
                }
                migrated = true;
            }
            // Schema v4 migration: split Discord into Discord (Voice) -> CHAT and Discord (Media) -> MEDIA
            if preset.schema_version < 4 {
                let mut voice_ch = ChannelId::Chat;
                preset.app_routes.retain(|r| {
                    if r.process_name.eq_ignore_ascii_case("Discord.exe") {
                        voice_ch = r.channel;
                        false
                    } else {
                        true
                    }
                });
                if !preset
                    .app_routes
                    .iter()
                    .any(|r| r.process_name.eq_ignore_ascii_case("Discord (Voice)"))
                {
                    preset.app_routes.push(AppRouteEntry {
                        process_name: "Discord (Voice)".to_string(),
                        channel: voice_ch,
                    });
                }
                if !preset
                    .app_routes
                    .iter()
                    .any(|r| r.process_name.eq_ignore_ascii_case("Discord (Media)"))
                {
                    preset.app_routes.push(AppRouteEntry {
                        process_name: "Discord (Media)".to_string(),
                        channel: ChannelId::Media,
                    });
                }
                migrated = true;
            }
            if migrated {
                preset.schema_version = PRESET_SCHEMA_VERSION;
                save_last_session(&preset);
            }
            return preset;
        }
    }
    MixerPreset::default()
}

fn write_file_atomic(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, contents)?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => {
            // On Windows, fs::rename can fail if the target is briefly held open;
            // fall back to direct write and clean up the temporary file.
            let res = fs::write(path, contents);
            let _ = fs::remove_file(&tmp);
            res
        }
    }
}

pub fn save_last_session(preset: &MixerPreset) {
    let path = presets_dir().join("_last_session.json");
    if let Ok(json) = serde_json::to_string_pretty(preset) {
        let _ = write_file_atomic(&path, &json);
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

fn window_state_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("AudioMix");
    let _ = fs::create_dir_all(&dir);
    dir.join("window_state.json")
}

pub fn load_window_geometry() -> Option<WindowGeometry> {
    let raw = fs::read_to_string(window_state_path()).ok()?;
    let g: WindowGeometry = serde_json::from_str(&raw).ok()?;
    if g.width < 900 || g.height < 600 || g.x < -4000 || g.x > 10000 || g.y < -3000 || g.y > 6000 {
        return None;
    }
    Some(g)
}

pub fn save_window_geometry(g: WindowGeometry) {
    if g.width < 900 || g.height < 600 || g.x < -4000 || g.y < -3000 {
        return;
    }
    if let Ok(json) = serde_json::to_string_pretty(&g) {
        let _ = fs::write(window_state_path(), json);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullBackupBundle {
    pub backup_schema_version: u32,
    pub app_version: String,
    pub active_session: MixerPreset,
    #[serde(default)]
    pub user_presets: Vec<MixerPreset>,
    #[serde(default)]
    pub window_geometry: Option<WindowGeometry>,
    #[serde(default)]
    pub frontend_prefs: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullBackupImportResult {
    pub preset: MixerPreset,
    pub restored_presets_count: usize,
    pub frontend_prefs: serde_json::Value,
}

pub fn load_all_user_presets() -> Vec<MixerPreset> {
    let factory_names: Vec<String> = factory_presets()
        .into_iter()
        .map(|p| p.name.to_ascii_lowercase())
        .collect();
    let mut out = Vec::new();
    let dir = presets_dir();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.file_name().and_then(|n| n.to_str()) == Some("_last_session.json") {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(raw) = fs::read_to_string(&path) {
                    if let Ok(preset) = serde_json::from_str::<MixerPreset>(&raw) {
                        if !factory_names.contains(&preset.name.to_ascii_lowercase()) {
                            out.push(preset);
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn restore_user_presets(presets: &[MixerPreset]) -> usize {
    let mut count = 0usize;
    for p in presets {
        if !factory_presets()
            .iter()
            .any(|fp| fp.name.eq_ignore_ascii_case(&p.name))
        {
            if save_user_preset(p.clone()).is_ok() {
                count += 1;
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use audio_engine::protocol::EqAbSlot;

    #[test]
    fn eq_ab_slots_roundtrip_and_legacy_defaults() {
        let mut preset = MixerPreset::default();
        let ch = &mut preset.channels[ChannelId::Game.index()];

        // Slot A has +4.5 dB on band 2; switch to Slot B and set -3.0 dB on band 4
        let mut slot_a = ch.eq_bands;
        slot_a[2].gain_db = 4.5;
        let mut slot_b = ch.eq_bands;
        slot_b[4].gain_db = -3.0;

        ch.eq_ab_slot = EqAbSlot::B;
        ch.eq_bands = slot_b;
        ch.eq_bands_alt = Some(slot_a);

        // Simulate restart via JSON serialization
        let json = serde_json::to_string(&preset).expect("serialize preset");
        let restored: MixerPreset = serde_json::from_str(&json).expect("deserialize preset");
        let r_ch = &restored.channels[ChannelId::Game.index()];
        assert_eq!(r_ch.eq_ab_slot, EqAbSlot::B);
        assert!((r_ch.eq_bands[4].gain_db - (-3.0)).abs() < 1e-5);
        assert!((r_ch.eq_bands[2].gain_db - 0.0).abs() < 1e-5);
        let alt = r_ch
            .eq_bands_alt
            .expect("Slot A must be preserved in eq_bands_alt");
        assert!((alt[2].gain_db - 4.5).abs() < 1e-5);
        assert!((alt[4].gain_db - 0.0).abs() < 1e-5);

        // Legacy JSON without eq_ab_slot / eq_bands_alt must still deserialize cleanly
        let mut legacy_val = serde_json::to_value(&preset).expect("preset to json value");
        if let Some(arr) = legacy_val.get_mut("channels").and_then(|c| c.as_array_mut()) {
            for item in arr.iter_mut() {
                if let Some(obj) = item.as_object_mut() {
                    obj.remove("eq_ab_slot");
                    obj.remove("eq_bands_alt");
                }
            }
        }
        let legacy: MixerPreset =
            serde_json::from_value(legacy_val).expect("deserialize legacy preset");
        assert_eq!(legacy.channels[0].eq_ab_slot, EqAbSlot::A);
        assert!(legacy.channels[0].eq_bands_alt.is_none());
    }
}
