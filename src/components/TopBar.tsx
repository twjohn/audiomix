import React, { useEffect, useRef, useState } from "react";
import {
  Activity,
  AudioLines,
  Cable,
  Check,
  Download,
  Palette,
  PictureInPicture2,
  Power,
  Radio,
  RotateCcw,
  Save,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Upload,
} from "lucide-react";
import {
  AudioDeviceList,
  CHANNEL_META,
  CHANNEL_ORDER,
  ChannelId,
  MeterFrame,
  PresetSummary,
} from "../types/mixer";
import { CustomColorConfig, resolveChannelColor, THEMES, ThemeId } from "../themes";

interface TopBarProps {
  presetName: string;
  presets: PresetSummary[];
  streamerMode: boolean;
  duckingEnabled: boolean;
  autostartEnabled: boolean;
  theme: ThemeId;
  customColors: CustomColorConfig;
  devices: AudioDeviceList;
  meterRef: React.MutableRefObject<MeterFrame>;
  onToggleStreamerMode: () => void;
  onToggleDucking: () => void;
  onToggleAutostart: () => void;
  onEnterMiniMode: () => void;
  onChangeTheme: (theme: ThemeId) => void;
  onChangeCustomColors: (colors: CustomColorConfig) => void;
  onOpenRouter: () => void;
  onOpenSonarImport: () => void;
  onApplyPreset: (name: string) => void;
  onSavePreset: (name: string) => void;
  onDeletePreset: (name: string) => void;
  onExportJson: () => void;
  onImportJson: (json: string) => void;
}

export const TopBar: React.FC<TopBarProps> = ({
  presetName,
  presets,
  streamerMode,
  duckingEnabled,
  autostartEnabled,
  theme,
  customColors,
  devices,
  meterRef,
  onToggleStreamerMode,
  onToggleDucking,
  onToggleAutostart,
  onEnterMiniMode,
  onChangeTheme,
  onChangeCustomColors,
  onOpenRouter,
  onOpenSonarImport,
  onApplyPreset,
  onSavePreset,
  onDeletePreset,
  onExportJson,
  onImportJson,
}) => {
  const [saving, setSaving] = useState(false);
  const [themeOpen, setThemeOpen] = useState(false);
  const [draftName, setDraftName] = useState(presetName);
  const [telemetry, setTelemetry] = useState({
    load: 0,
    xruns: 0,
    sr: 48000,
    buf: 128,
    duckingActive: false,
    duckingDb: 0,
  });
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const themePickerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!themeOpen) return;
    const onMouseDown = (e: MouseEvent) => {
      if (
        themePickerRef.current &&
        !themePickerRef.current.contains(e.target as Node)
      ) {
        setThemeOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setThemeOpen(false);
    };
    window.addEventListener("mousedown", onMouseDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [themeOpen]);

  useEffect(() => {
    setDraftName(presetName);
  }, [presetName]);

  // Low-frequency telemetry readout (~3 Hz, paused when hidden in tray)
  useEffect(() => {
    const id = window.setInterval(() => {
      if (document.hidden) return;
      const m = meterRef.current;
      const nextLoad = Math.round(m.callback_load_pct * 10) / 10;
      const nextSr = m.sample_rate || devices.engine_sample_rate;
      const nextBuf = m.buffer_frames || 128;
      const nextDuckDb = Math.round(m.ducking_db);
      setTelemetry((prev) =>
        prev.load === nextLoad &&
        prev.xruns === m.xrun_count &&
        prev.sr === nextSr &&
        prev.buf === nextBuf &&
        prev.duckingActive === m.ducking_active &&
        prev.duckingDb === nextDuckDb
          ? prev
          : {
              load: nextLoad,
              xruns: m.xrun_count,
              sr: nextSr,
              buf: nextBuf,
              duckingActive: m.ducking_active,
              duckingDb: nextDuckDb,
            }
      );
    }, 350);
    return () => window.clearInterval(id);
  }, [meterRef, devices.engine_sample_rate]);

  const currentSummary = presets.find((p) => p.name === presetName);

  const handleImportFile = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        onImportJson(reader.result);
      }
    };
    reader.readAsText(file);
    e.target.value = "";
  };

  return (
    <header className="top-bar">
      <div className="brand">
        <div className="brand-mark">
          <SlidersHorizontal size={17} color="#ffffff" />
        </div>
        <div>
          <div className="brand-title">AUDIOMIX</div>
          <div className="brand-sub">Real-Time Rust DSP Console</div>
        </div>
      </div>

      <div className="top-controls">
        {/* Preset Selector & Save/Import/Export */}
        {saving ? (
          <div style={{ display: "flex", alignItems: "center", gap: 5 }}>
            <input
              type="text"
              value={draftName}
              onChange={(e) => setDraftName(e.target.value)}
              placeholder="Preset name..."
              autoFocus
              onKeyDown={(e) => {
                if (e.key === "Enter" && draftName.trim()) {
                  onSavePreset(draftName.trim());
                  setSaving(false);
                } else if (e.key === "Escape") {
                  setSaving(false);
                }
              }}
            />
            <button
              className="btn small active"
              onClick={() => {
                if (draftName.trim()) {
                  onSavePreset(draftName.trim());
                  setSaving(false);
                }
              }}
            >
              Save
            </button>
            <button className="btn small" onClick={() => setSaving(false)}>
              Cancel
            </button>
          </div>
        ) : (
          <div style={{ display: "flex", alignItems: "center", gap: 5 }}>
            <select
              value={presetName}
              onChange={(e) => onApplyPreset(e.target.value)}
              title="Select mixer preset profile"
            >
              {presets.map((p) => (
                <option key={p.name} value={p.name}>
                  {p.is_factory ? "★ " : ""}
                  {p.name}
                </option>
              ))}
            </select>
            <button
              className="btn small"
              onClick={() => setSaving(true)}
              title="Save current mixer state as JSON preset"
            >
              <Save size={12} /> Save
            </button>
            {currentSummary && !currentSummary.is_factory && (
              <button
                className="btn small danger"
                onClick={() => onDeletePreset(presetName)}
                title="Delete user preset"
              >
                <Trash2 size={12} />
              </button>
            )}
            <button
              className="btn small"
              onClick={onExportJson}
              title="Export preset JSON"
            >
              <Download size={12} />
            </button>
            <button
              className="btn small"
              onClick={() => fileInputRef.current?.click()}
              title="Import preset JSON"
            >
              <Upload size={12} />
            </button>
            <input
              ref={fileInputRef}
              type="file"
              accept=".json,application/json"
              style={{ display: "none" }}
              onChange={handleImportFile}
            />
          </div>
        )}

        {/* Streamer Mode (Dual-Mix) Toggle */}
        <button
          className={`btn ${streamerMode ? "stream-active" : ""}`}
          onClick={onToggleStreamerMode}
          title="Enable Dual-Mix Streamer Mode (independent Personal + Stream buses)"
        >
          <Radio size={13} />
          Streamer Mode: {streamerMode ? "ON" : "OFF"}
        </button>

        {/* Auto-Ducking (Voice Priority) Toggle */}
        <button
          className={`btn small ${
            telemetry.duckingActive
              ? "ducking-live"
              : duckingEnabled
                ? "active"
                : ""
          }`}
          onClick={onToggleDucking}
          title="Auto-Ducking (Voice Priority): smoothly dips Media/Game when Chat or Mic speaks (configure in Apps & Devices)"
        >
          <AudioLines size={12} />
          {telemetry.duckingActive
            ? `Duck ${telemetry.duckingDb.toFixed(0)}dB`
            : `Ducking: ${duckingEnabled ? "ON" : "OFF"}`}
        </button>

        {/* SteelSeries GG Sonar Importer */}
        <button
          className="btn"
          onClick={onOpenSonarImport}
          title="Import active EQs, DSP, volumes, and presets from SteelSeries GG Sonar"
          style={{ borderColor: "rgba(251, 146, 60, 0.45)", color: "#fed7aa" }}
        >
          <Sparkles size={13} color="#fb923c" /> Import GG
        </button>

        {/* Windows Boot Startup Toggle */}
        <button
          className={`btn small ${autostartEnabled ? "active" : ""}`}
          onClick={onToggleAutostart}
          title="Automatically launch AudioMix minimized in the system tray when Windows boots"
        >
          <Power size={12} /> Boot: {autostartEnabled ? "ON" : "OFF"}
        </button>

        {/* Device & App Routing Modal Trigger */}
        <button className="btn" onClick={onOpenRouter}>
          <Cable size={13} /> Apps &amp; Devices
        </button>

        {/* Compact Floating Mini-Mode Button */}
        <button
          className="btn small"
          onClick={onEnterMiniMode}
          title="Switch to compact always-on-top Mini-Mode bar for a second monitor"
        >
          <PictureInPicture2 size={13} /> Mini
        </button>

        {/* Console Theme & Custom Color Switcher */}
        <div className="theme-picker-wrap" ref={themePickerRef}>
          <button
            className={`btn small ${themeOpen ? "active" : ""}`}
            onClick={() => setThemeOpen((o) => !o)}
            title="Switch console theme & customize accent/channel colors"
          >
            <Palette size={13} />
          </button>
          {themeOpen && (
            <div className="theme-popover">
              <div className="theme-popover-title">Console Theme</div>
              {THEMES.map((t) => {
                const isSelected = t.id === theme;
                return (
                  <button
                    key={t.id}
                    className={`theme-option-btn ${isSelected ? "selected" : ""}`}
                    onClick={() => {
                      onChangeTheme(t.id);
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div
                        style={{
                          fontSize: 11.5,
                          fontWeight: 600,
                          display: "flex",
                          alignItems: "center",
                          gap: 5,
                        }}
                      >
                        {t.name}
                        {isSelected && <Check size={11} />}
                      </div>
                      <div style={{ fontSize: 10, color: "var(--text-muted)" }}>
                        {t.description}
                      </div>
                    </div>
                    <span className="theme-swatches">
                      {t.swatches.map((hex, i) => (
                        <span
                          key={i}
                          className="theme-swatch-dot"
                          style={{ background: hex }}
                        />
                      ))}
                    </span>
                  </button>
                );
              })}

              {/* Custom Accent & Per-Channel Color Overrides */}
              <div className="color-picker-section">
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    marginBottom: 4,
                  }}
                >
                  <span className="theme-popover-title" style={{ padding: 0 }}>
                    Custom Colors
                  </span>
                  {(customColors.accent ||
                    Object.keys(customColors.channels).length > 0) && (
                    <button
                      className="btn small"
                      style={{ padding: "1px 5px", fontSize: 10 }}
                      onClick={() =>
                        onChangeCustomColors({ accent: null, channels: {} })
                      }
                      title="Reset custom accent & channel colors to theme defaults"
                    >
                      <RotateCcw size={9} /> Reset
                    </button>
                  )}
                </div>

                <label className="color-row">
                  <span>UI Accent</span>
                  <input
                    type="color"
                    value={customColors.accent ?? "#38bdf8"}
                    onChange={(e) =>
                      onChangeCustomColors({
                        ...customColors,
                        accent: e.target.value,
                      })
                    }
                  />
                </label>

                <div className="channel-color-grid">
                  {CHANNEL_ORDER.map((chId: ChannelId) => {
                    const resolved = resolveChannelColor(chId, customColors).color;
                    return (
                      <label
                        key={chId}
                        className="channel-color-item"
                        title={`Customize ${CHANNEL_META[chId].label} strip & EQ color`}
                      >
                        <input
                          type="color"
                          value={resolved}
                          onChange={(e) =>
                            onChangeCustomColors({
                              ...customColors,
                              channels: {
                                ...customColors.channels,
                                [chId]: e.target.value,
                              },
                            })
                          }
                        />
                        <span>{CHANNEL_META[chId].label}</span>
                      </label>
                    );
                  })}
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Live RT Engine Telemetry */}
        <div
          className="telemetry-pill"
          title={`Personal Output: ${devices.active_personal_output ?? "Fallback Clock"}`}
        >
          <span
            className={`status-dot ${devices.stream_healthy && telemetry.load < 50 ? "" : "warn"}`}
          />
          <Activity size={12} />
          <span>{(telemetry.sr / 1000).toFixed(1)}kHz</span>
          <span>·</span>
          <span>DSP {telemetry.load.toFixed(1)}%</span>
          <span>·</span>
          <span>XRUN {telemetry.xruns}</span>
        </div>
      </div>
    </header>
  );
};
