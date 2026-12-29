import React, { useEffect, useRef, useState } from "react";
import {
  Activity,
  ArrowLeftRight,
  AudioLines,
  Copy,
  Download,
  Headphones,
  Minus,
  MoreHorizontal,
  PictureInPicture2,
  Radio,
  Save,
  Settings,
  SlidersHorizontal,
  Speaker,
  Square,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import {
  AudioDeviceList,
  MeterFrame,
  PresetSummary,
  shortDeviceLabel,
} from "../types/mixer";
import { isTauriRuntime, mixerApi } from "../utils/tauriBridge";

interface TopBarProps {
  presetName: string;
  presets: PresetSummary[];
  streamerMode: boolean;
  duckingEnabled: boolean;
  activePersonalOutput: string | null;
  quickOutputA: string | null;
  quickOutputB: string | null;
  devices: AudioDeviceList;
  meterRef: React.MutableRefObject<MeterFrame>;
  onToggleStreamerMode: () => void;
  onToggleDucking: () => void;
  onToggleQuickOutput: () => void;
  onEnterMiniMode: () => void;
  onOpenSettings: () => void;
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
  activePersonalOutput,
  quickOutputA,
  quickOutputB,
  devices,
  meterRef,
  onToggleStreamerMode,
  onToggleDucking,
  onToggleQuickOutput,
  onEnterMiniMode,
  onOpenSettings,
  onApplyPreset,
  onSavePreset,
  onDeletePreset,
  onExportJson,
  onImportJson,
}) => {
  const [saving, setSaving] = useState(false);
  const [presetMenuOpen, setPresetMenuOpen] = useState(false);
  const [draftName, setDraftName] = useState(presetName);
  const [isMaximized, setIsMaximized] = useState(false);
  const [telemetry, setTelemetry] = useState({
    load: 0,
    xruns: 0,
    sr: 48000,
    buf: 128,
    duckingActive: false,
    duckingDb: 0,
  });
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const presetMenuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!presetMenuOpen) return;
    const onMouseDown = (e: MouseEvent) => {
      if (
        presetMenuRef.current &&
        !presetMenuRef.current.contains(e.target as Node)
      ) {
        setPresetMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPresetMenuOpen(false);
    };
    window.addEventListener("mousedown", onMouseDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [presetMenuOpen]);

  useEffect(() => {
    setDraftName(presetName);
  }, [presetName]);

  // Sync frameless window maximized state (tracks button clicks, double-click, Win+Up, Aero Snap)
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    const applyMax = (max: boolean) => {
      if (cancelled) return;
      setIsMaximized(max);
      document.documentElement.dataset.maximized = max ? "true" : "false";
    };
    void mixerApi.windowIsMaximized().then(applyMax);
    let unlisten: (() => void) | null = null;
    void mixerApi.subscribeWindowMaximized(applyMax).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const handleTitlebarMouseDown = (e: React.MouseEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (
      target?.closest(
        "button, input, select, option, a, .topbar-dropdown, .win-controls"
      )
    ) {
      return;
    }
    if (e.detail === 2) {
      void mixerApi.windowToggleMaximize().then((max) => {
        setIsMaximized(max);
        document.documentElement.dataset.maximized = max ? "true" : "false";
      });
    } else if (e.detail === 1) {
      mixerApi.windowStartDrag();
    }
  };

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
    <header className="top-bar" onMouseDown={handleTitlebarMouseDown}>
      {/* Left: Brand */}
      <div className="brand">
        <div className="brand-mark">
          <SlidersHorizontal size={17} color="#ffffff" />
        </div>
        <div>
          <div className="brand-title">AUDIOMIX</div>
          <div className="brand-sub">Digital Audio Console</div>
        </div>
      </div>

      {/* Right / Center: Organized Studio Control Groups */}
      <div className="top-controls">
        {/* Group 1: Compact Preset Switcher + Overflow Menu */}
        <div className="topbar-group">
          {saving ? (
            <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
              <input
                type="text"
                value={draftName}
                onChange={(e) => setDraftName(e.target.value)}
                placeholder="Preset name..."
                autoFocus
                style={{ width: 135 }}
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
            <>
              <select
                value={presetName}
                onChange={(e) => onApplyPreset(e.target.value)}
                title="Select mixer preset profile"
                className="topbar-preset-select"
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
                title="Save current mixer state as a preset"
              >
                <Save size={12} /> Save
              </button>
              <div className="topbar-menu-wrap" ref={presetMenuRef}>
                <button
                  className={`btn small ${presetMenuOpen ? "active" : ""}`}
                  onClick={() => setPresetMenuOpen((o) => !o)}
                  title="Preset actions (Export, Import, Delete)"
                >
                  <MoreHorizontal size={13} />
                </button>
                {presetMenuOpen && (
                  <div className="topbar-dropdown">
                    <button
                      className="topbar-dropdown-item"
                      onClick={() => {
                        setPresetMenuOpen(false);
                        onExportJson();
                      }}
                    >
                      <Download size={12} /> Export Preset (.json)
                    </button>
                    <button
                      className="topbar-dropdown-item"
                      onClick={() => {
                        setPresetMenuOpen(false);
                        if (isTauriRuntime()) {
                          void mixerApi
                            .pickJsonFile("Import AudioMix Preset (.json)")
                            .then((json) => {
                              if (json) onImportJson(json);
                            })
                            .catch((err) => {
                              console.error("Failed to pick preset JSON:", err);
                            });
                        } else {
                          fileInputRef.current?.click();
                        }
                      }}
                    >
                      <Upload size={12} /> Import Preset (.json)
                    </button>
                    {currentSummary && !currentSummary.is_factory && (
                      <>
                        <div className="topbar-dropdown-sep" />
                        <button
                          className="topbar-dropdown-item danger"
                          onClick={() => {
                            setPresetMenuOpen(false);
                            onDeletePreset(presetName);
                          }}
                        >
                          <Trash2 size={12} /> Delete &quot;{presetName}&quot;
                        </button>
                      </>
                    )}
                  </div>
                )}
              </div>
              <input
                ref={fileInputRef}
                type="file"
                accept=".json,application/json"
                style={{ display: "none" }}
                onChange={handleImportFile}
              />
            </>
          )}
        </div>

        <div className="topbar-divider" />

        {/* Group 2: Live Mixing Modes */}
        <div className="topbar-group">
          <button
            className={`btn small ${streamerMode ? "stream-active" : ""}`}
            onClick={onToggleStreamerMode}
            title="Dual-Mix Streamer Mode (independent Personal + Stream buses)"
          >
            <Radio size={12} />
            Streamer
          </button>

          <button
            className={`btn small ${
              telemetry.duckingActive
                ? "ducking-live"
                : duckingEnabled
                  ? "active"
                  : ""
            }`}
            onClick={onToggleDucking}
            title="Auto-Ducking (Voice Priority): smoothly dips Media/Game when Chat or Mic speaks"
          >
            <AudioLines size={12} />
            {telemetry.duckingActive
              ? `Duck ${telemetry.duckingDb.toFixed(0)}dB`
              : "Ducking"}
          </button>
        </div>

        <div className="topbar-divider" />

        {/* Group 3: Quick Actions & Control Center */}
        <div className="topbar-group">
          {(() => {
            const curOut = activePersonalOutput ?? devices.active_personal_output;
            const isOnB =
              Boolean(quickOutputB) &&
              curOut?.toLowerCase() === quickOutputB?.toLowerCase();
            const isConfigured = Boolean(quickOutputA && quickOutputB);
            const nextTarget = isOnB ? quickOutputA : quickOutputB;
            return (
              <button
                className={`btn small topbar-output-btn ${isConfigured ? "configured" : ""}`}
                onClick={onToggleQuickOutput}
                title={
                  isConfigured
                    ? `1-Click Output Switch: currently "${curOut ?? "Default"}" → click to switch to "${nextTarget}"`
                    : "1-Click Output Switch (A ↔ B): flip between your two favorite playback outputs (configure in Settings → Audio Devices)"
                }
              >
                {isOnB ? <Speaker size={12} /> : <Headphones size={12} />}
                <span className="topbar-output-label">
                  {isConfigured ? shortDeviceLabel(curOut) : "A ↔ B"}
                </span>
                <ArrowLeftRight size={10} style={{ opacity: 0.7 }} />
              </button>
            );
          })()}

          <button
            className="btn small"
            onClick={onEnterMiniMode}
            title="Switch to floating translucent Pinned HUD Widget"
          >
            <PictureInPicture2 size={12} /> Mini
          </button>

          <button
            className="btn small"
            onClick={onOpenSettings}
            title="Open AudioMix Control Center (Apps, Devices, Virtual Speakers, HUD, Themes & System)"
          >
            <Settings size={12} /> Settings
          </button>
        </div>

        {/* Group 4: Live RT Engine Telemetry */}
        <div
          className="telemetry-pill"
          title={`Personal Output: ${devices.active_personal_output ?? "Fallback Clock"}`}
        >
          <span
            className={`status-dot ${devices.stream_healthy && telemetry.load < 50 ? "" : "warn"}`}
          />
          <Activity size={11} />
          <span>{(telemetry.sr / 1000).toFixed(1)}kHz</span>
          <span>·</span>
          <span>DSP {telemetry.load.toFixed(1)}%</span>
          <span>·</span>
          <span>XRUN {telemetry.xruns}</span>
        </div>

        <div className="topbar-divider" />

        {/* Group 5: Custom Themed Window Chrome Controls */}
        <div className="win-controls">
          <button
            type="button"
            className="win-ctrl-btn"
            onClick={() => mixerApi.windowMinimize()}
            title="Minimize"
            aria-label="Minimize window"
          >
            <Minus size={13} />
          </button>
          <button
            type="button"
            className="win-ctrl-btn"
            onClick={() =>
              void mixerApi.windowToggleMaximize().then((max) => {
                setIsMaximized(max);
                document.documentElement.dataset.maximized = max ? "true" : "false";
              })
            }
            title={isMaximized ? "Restore Down" : "Maximize"}
            aria-label={isMaximized ? "Restore window" : "Maximize window"}
          >
            {isMaximized ? (
              <Copy size={11} style={{ transform: "scaleX(-1)" }} />
            ) : (
              <Square size={11} />
            )}
          </button>
          <button
            type="button"
            className="win-ctrl-btn close"
            onClick={() => mixerApi.windowClose()}
            title="Close to System Tray"
            aria-label="Close to System Tray"
          >
            <X size={14} />
          </button>
        </div>
      </div>
    </header>
  );
};
