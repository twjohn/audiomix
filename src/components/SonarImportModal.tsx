import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  CheckCircle2,
  Database,
  Download,
  Library,
  RefreshCw,
  Search,
  Sparkles,
  Star,
  X,
} from "lucide-react";
import {
  CHANNEL_META,
  CHANNEL_ORDER,
  ChannelId,
  MixerPreset,
  SonarConfigSummary,
  SonarImportOptions,
  SonarPreview,
} from "../types/mixer";
import { mixerApi } from "../utils/tauriBridge";

interface SonarImportModalProps {
  onClose: () => void;
  onImported: (preset: MixerPreset, summaryMessage: string) => void;
}

export const SonarImportModal: React.FC<SonarImportModalProps> = ({
  onClose,
  onImported,
}) => {
  const [tab, setTab] = useState<"active" | "library">("active");
  const [customPath, setCustomPath] = useState("");
  const [loading, setLoading] = useState(true);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<SonarPreview | null>(null);

  // Import option toggles
  const [importDsp, setImportDsp] = useState(true);
  const [importVolumes, setImportVolumes] = useState(true);
  const [importDevices, setImportDevices] = useState(true);
  const [saveAsPreset, setSaveAsPreset] = useState(true);
  const [presetName, setPresetName] = useState("SteelSeries GG Import");

  // Library browser state
  const [libChannel, setLibChannel] = useState<ChannelId>("game");
  const [libSearch, setLibSearch] = useState("");
  const [libConfigs, setLibConfigs] = useState<SonarConfigSummary[]>([]);
  const [libLoading, setLibLoading] = useState(false);

  const loadPreview = useCallback(async (pathOverride?: string) => {
    setLoading(true);
    setError(null);
    try {
      const p = pathOverride?.trim() ? pathOverride.trim() : null;
      const result = await mixerApi.previewSteelSeriesSonar(p);
      setPreview(result);
    } catch (err) {
      setPreview(null);
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadPreview();
  }, [loadPreview]);

  useEffect(() => {
    if (tab !== "library" || !preview) return;
    let active = true;
    setLibLoading(true);
    mixerApi
      .listSonarChannelPresets(libChannel, customPath.trim() || null)
      .then((list) => {
        if (active) setLibConfigs(list);
      })
      .catch((err) => {
        if (active) setError(String(err));
      })
      .finally(() => {
        if (active) setLibLoading(false);
      });
    return () => {
      active = false;
    };
  }, [tab, libChannel, preview, customPath]);

  const filteredConfigs = useMemo(() => {
    const q = libSearch.trim().toLowerCase();
    if (!q) return libConfigs;
    return libConfigs.filter((c) => c.name.toLowerCase().includes(q));
  }, [libConfigs, libSearch]);

  const handleRunImport = async () => {
    setImporting(true);
    setError(null);
    try {
      const options: SonarImportOptions = {
        db_path: customPath.trim() || null,
        import_dsp: importDsp,
        import_volumes: importVolumes,
        import_devices: importDevices,
        save_as_preset: saveAsPreset,
        preset_name: presetName.trim() || "SteelSeries GG Import",
      };
      const updated = await mixerApi.importSteelSeriesSonar(options);
      onImported(updated, `Imported SteelSeries GG Sonar setup ("${updated.name}")`);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setImporting(false);
    }
  };

  const handleApplyLibraryConfig = async (cfg: SonarConfigSummary) => {
    setImporting(true);
    setError(null);
    try {
      const updated = await mixerApi.applySonarChannelPreset(
        cfg.channel,
        cfg.id,
        customPath.trim() || null
      );
      onImported(
        updated,
        `Applied Sonar preset "${cfg.name}" to ${CHANNEL_META[cfg.channel].label}`
      );
    } catch (err) {
      setError(String(err));
    } finally {
      setImporting(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-panel" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Sparkles size={16} color="#fb923c" />
            <span style={{ fontWeight: 700, fontSize: 14 }}>
              Import SteelSeries GG (Sonar) Setup
            </span>
          </div>
          <div style={{ display: "flex", gap: 6 }}>
            <button
              className={`btn small ${tab === "active" ? "active" : ""}`}
              onClick={() => setTab("active")}
            >
              <Download size={12} /> Active Setup
            </button>
            <button
              className={`btn small ${tab === "library" ? "active" : ""}`}
              onClick={() => setTab("library")}
              disabled={!preview}
            >
              <Library size={12} /> Sonar Library{" "}
              {preview ? `(${preview.total_library_presets})` : ""}
            </button>
            <button className="btn small" onClick={onClose}>
              <X size={13} /> Close
            </button>
          </div>
        </div>

        <div className="modal-body">
          {/* Read-only DB Path Bar */}
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Database size={14} color="#94a3b8" />
            <input
              type="text"
              style={{ flex: 1, fontFamily: "Consolas, monospace", fontSize: 11 }}
              value={customPath}
              onChange={(e) => setCustomPath(e.target.value)}
              placeholder={
                preview?.db_path ??
                "C:\\ProgramData\\SteelSeries\\GG\\apps\\sonar\\db\\database.db"
              }
            />
            <button
              className="btn small"
              onClick={() => void loadPreview(customPath)}
              disabled={loading}
            >
              <RefreshCw size={12} /> Scan
            </button>
          </div>

          {error && (
            <div
              style={{
                padding: "9px 12px",
                borderRadius: 7,
                background: "rgba(244, 63, 94, 0.14)",
                border: "1px solid rgba(244, 63, 94, 0.45)",
                color: "#fecdd3",
                fontSize: 12,
              }}
            >
              {error}
            </div>
          )}

          {loading ? (
            <div style={{ padding: 28, textAlign: "center", color: "#94a3b8" }}>
              Reading SteelSeries GG Sonar database (read-only)...
            </div>
          ) : !preview ? (
            <div style={{ padding: 20, textAlign: "center", color: "#64748b" }}>
              Could not locate a SteelSeries GG Sonar database. Enter a custom path to
              `database.db` above and click Scan.
            </div>
          ) : tab === "active" ? (
            <>
              {/* Detected Global Summary */}
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(3, 1fr)",
                  gap: 8,
                }}
              >
                <div className="dsp-module-card" style={{ gap: 3 }}>
                  <span className="dsp-module-header">Sonar Mode</span>
                  <span style={{ fontWeight: 700, color: "#38bdf8" }}>
                    {preview.mode} · Master {preview.master_volume_pct}%
                    {preview.master_muted ? " (Muted)" : ""}
                  </span>
                </div>
                <div className="dsp-module-card" style={{ gap: 3 }}>
                  <span className="dsp-module-header">Output Device</span>
                  <span style={{ fontSize: 11, color: "#f1f5f9" }}>
                    {preview.personal_output_device ?? "System Default"}
                  </span>
                </div>
                <div className="dsp-module-card" style={{ gap: 3 }}>
                  <span className="dsp-module-header">Mic Input Device</span>
                  <span style={{ fontSize: 11, color: "#f1f5f9" }}>
                    {preview.mic_input_device ?? "Not set"}
                  </span>
                </div>
              </div>

              {/* 5-Channel Detected Preview */}
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                <div className="dsp-module-header">
                  <span>Detected Active Sonar Channel Profiles (Read-Only Snapshot)</span>
                </div>
                {preview.channels.map((ch) => {
                  const meta = CHANNEL_META[ch.channel];
                  return (
                    <div key={ch.channel} className="session-row">
                      <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                        <span
                          style={{
                            width: 4,
                            height: 26,
                            borderRadius: 3,
                            background: meta.color,
                          }}
                        />
                        <div>
                          <div style={{ fontWeight: 700, fontSize: 12 }}>
                            <span style={{ color: meta.color }}>{meta.label}</span>
                            <span style={{ color: "#64748b", margin: "0 6px" }}>→</span>
                            <span>{ch.sonar_preset_name}</span>
                          </div>
                          <div
                            style={{
                              fontSize: 10,
                              color: "#94a3b8",
                              fontFamily: "Consolas, monospace",
                            }}
                          >
                            Vol {ch.classic_volume_pct}%
                            {ch.classic_muted ? " (Muted)" : ""} · EQ{" "}
                            {ch.eq_enabled ? `${ch.active_eq_bands} active bands` : "Off"}
                            {ch.channel === "mic" && ch.denoise_enabled
                              ? ` · ClearCast AI ${ch.denoise_pct}%`
                              : ""}
                            {ch.gate_enabled ? " · Gate ON" : ""}
                            {ch.compressor_enabled ? " · Stabilizer/Comp ON" : ""}
                          </div>
                        </div>
                      </div>
                      <CheckCircle2 size={15} color="#34d399" />
                    </div>
                  );
                })}
              </div>

              {/* Import Options */}
              <div className="dsp-module-card" style={{ gap: 8 }}>
                <div className="dsp-module-header">Import Options</div>
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(2, 1fr)",
                    gap: 8,
                    fontSize: 12,
                  }}
                >
                  <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                    <input
                      type="checkbox"
                      checked={importDsp}
                      onChange={(e) => setImportDsp(e.target.checked)}
                    />
                    10-Band EQs, AI Noise Canceling, Gate &amp; Stabilizer
                  </label>
                  <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                    <input
                      type="checkbox"
                      checked={importVolumes}
                      onChange={(e) => setImportVolumes(e.target.checked)}
                    />
                    Channel Volumes, Mutes &amp; Classic/Stream Mode
                  </label>
                  <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                    <input
                      type="checkbox"
                      checked={importDevices}
                      onChange={(e) => setImportDevices(e.target.checked)}
                    />
                    Hardware Output &amp; Mic Input Devices
                  </label>
                  <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                    <input
                      type="checkbox"
                      checked={saveAsPreset}
                      onChange={(e) => setSaveAsPreset(e.target.checked)}
                    />
                    Save as AudioMix Preset
                  </label>
                </div>

                {saveAsPreset && (
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>Preset Name:</span>
                    <input
                      type="text"
                      value={presetName}
                      onChange={(e) => setPresetName(e.target.value)}
                      style={{ flex: 1 }}
                    />
                  </div>
                )}

                <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 4 }}>
                  <button className="btn" onClick={onClose}>
                    Cancel
                  </button>
                  <button
                    className="btn active"
                    onClick={() => void handleRunImport()}
                    disabled={importing || (!importDsp && !importVolumes && !importDevices)}
                  >
                    <Download size={13} />
                    {importing ? "Importing..." : "Import SteelSeries GG Setup"}
                  </button>
                </div>
              </div>
            </>
          ) : (
            /* Sonar Library Browser Tab */
            <>
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <div className="route-pills">
                  {CHANNEL_ORDER.map((ch) => {
                    const active = libChannel === ch;
                    const col = CHANNEL_META[ch].color;
                    return (
                      <button
                        key={ch}
                        className="btn small"
                        style={
                          active
                            ? { background: `${col}26`, borderColor: col, color: col }
                            : undefined
                        }
                        onClick={() => setLibChannel(ch)}
                      >
                        {CHANNEL_META[ch].label}
                      </button>
                    );
                  })}
                </div>
                <div
                  style={{
                    flex: 1,
                    display: "flex",
                    alignItems: "center",
                    gap: 6,
                    minWidth: 180,
                  }}
                >
                  <Search size={13} color="#64748b" />
                  <input
                    type="text"
                    value={libSearch}
                    onChange={(e) => setLibSearch(e.target.value)}
                    placeholder={`Filter ${CHANNEL_META[libChannel].label} presets...`}
                    style={{ width: "100%" }}
                  />
                </div>
              </div>

              <div
                style={{
                  maxHeight: 360,
                  overflowY: "auto",
                  display: "flex",
                  flexDirection: "column",
                  gap: 5,
                }}
              >
                {libLoading ? (
                  <div style={{ padding: 20, textAlign: "center", color: "#94a3b8" }}>
                    Loading Sonar presets...
                  </div>
                ) : (
                  filteredConfigs.map((cfg) => (
                    <div key={cfg.id} className="session-row">
                      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                        {cfg.is_favorite && <Star size={12} color="#fbbf24" fill="#fbbf24" />}
                        <span style={{ fontWeight: cfg.is_selected ? 700 : 500 }}>
                          {cfg.name}
                        </span>
                        {cfg.is_selected && (
                          <span className="dsp-chip on" style={{ fontSize: 9 }}>
                            ACTIVE IN GG
                          </span>
                        )}
                      </div>
                      <button
                        className="btn small active"
                        disabled={importing}
                        onClick={() => void handleApplyLibraryConfig(cfg)}
                      >
                        Apply to {CHANNEL_META[cfg.channel].label}
                      </button>
                    </div>
                  ))
                )}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
};
