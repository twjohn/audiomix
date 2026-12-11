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
    } else {
        trimmed.to_string()
    }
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
    preset.schema_version = PRESET_SCHEMA_VERSION;
    let file_name = format!("{}.json", sanitize_filename(&preset.name));
    let path = presets_dir().join(file_name);
    let json = serde_json::to_string_pretty(&preset)
        .map_err(|e| format!("Failed to serialize preset: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write preset file: {e}"))?;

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

pub fn load_last_session() -> MixerPreset {
    let path = presets_dir().join("_last_session.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut preset) = serde_json::from_str::<MixerPreset>(&raw) {
            // Schema v3 migration: route Windows System Sounds to AUX by default once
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
                preset.schema_version = PRESET_SCHEMA_VERSION;
                save_last_session(&preset);
            }
            return preset;
        }
    }
    MixerPreset::default()
}

pub fn save_last_session(preset: &MixerPreset) {
    let path = presets_dir().join("_last_session.json");
    if let Ok(json) = serde_json::to_string_pretty(preset) {
        let _ = fs::write(path, json);
    }
}
