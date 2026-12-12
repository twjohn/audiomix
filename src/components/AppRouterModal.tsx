import React, { useRef } from "react";
import {
  AudioLines,
  Cable,
  Download,
  Eye,
  EyeOff,
  Headphones,
  Link2,
  Power,
  Radio,
  RefreshCw,
  Unlink,
  Upload,
  Waves,
  X,
} from "lucide-react";
import {
  AppAudioSession,
  AudioDeviceList,
  BusId,
  CHANNEL_META,
  CHANNEL_ORDER,
  ChannelId,
  DuckingConfig,
  MixerPreset,
} from "../types/mixer";

interface AppRouterModalProps {
  preset: MixerPreset;
  devices: AudioDeviceList;
  sessions: AppAudioSession[];
  onClose: () => void;
  onRefresh: () => void;
  onAssignApp: (processName: string, channel: ChannelId | null) => void;
  onSetOutputDevice: (bus: BusId, device: string | null) => void;
  onSetChannelOutputDevice: (channel: ChannelId, device: string | null) => void;
  onToggleLinkOutputs: () => void;
  onSetChannelInputDevice: (channel: ChannelId, device: string | null) => void;
  onSetAppHidden: (processName: string, hidden: boolean) => void;
  onToggleShowTestGen: () => void;
  onSetDucking: (cfg: DuckingConfig) => void;
  onToggleVirtualDspMode: () => void;
  onExportFullBackup: () => void;
  onImportFullBackup: (json: string) => void;
}

const APP_CHANNELS: ChannelId[] = ["game", "chat", "media", "aux"];

export const AppRouterModal: React.FC<AppRouterModalProps> = ({
  preset,
  devices,
  sessions,
  onClose,
  onRefresh,
  onAssignApp,
  onSetOutputDevice,
  onSetChannelOutputDevice,
  onToggleLinkOutputs,
  onSetChannelInputDevice,
  onSetAppHidden,
  onToggleShowTestGen,
  onSetDucking,
  onToggleVirtualDspMode,
  onExportFullBackup,
  onImportFullBackup,
}) => {
  const hiddenSet = new Set(preset.hidden_apps.map((h) => h.toLowerCase()));
  const backupInputRef = useRef<HTMLInputElement | null>(null);
  const duck = preset.ducking ?? {
    enabled: false,
    trigger_chat: true,
    trigger_mic: true,
    target_media: true,
    target_game: false,
    threshold_db: -34,
    reduction_db: -10,
    release_ms: 650,
    min_trigger_ms: 150,
  };

  const handleBackupFile = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        onImportFullBackup(reader.result);
      }
    };
    reader.readAsText(file);
    e.target.value = "";
  };
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-panel" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Cable size={16} color="#38bdf8" />
            <span style={{ fontWeight: 700, fontSize: 14 }}>
              WASAPI Device Routing &amp; App Session Mixer
            </span>
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            <button
              className={`btn small ${preset.show_test_gen ? "active" : ""}`}
              onClick={onToggleShowTestGen}
              title="Show or hide the built-in DSP test signal generator dropdown on mixer channel headers"
            >
              <Waves size={12} /> Test Gen: {preset.show_test_gen ? "ON" : "OFF"}
            </button>
            <button className="btn small" onClick={onRefresh}>
              <RefreshCw size={12} /> Refresh
            </button>
            <button className="btn small" onClick={onClose}>
              <X size={13} /> Close
            </button>
          </div>
        </div>

        <div className="modal-body">
          {/* Sonar-Style Virtual DSP Mode (Live 10-Band EQ / Compressor / Bass / Width for Windows Apps) */}
          <div
            className="dsp-module-card"
            style={{
              gap: 8,
              borderColor: preset.virtual_dsp_mode
                ? "rgba(52, 211, 153, 0.55)"
                : "var(--border-subtle)",
            }}
          >
            <div className="dsp-module-header">
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <Waves size={13} color={preset.virtual_dsp_mode ? "#34d399" : "var(--accent-personal)"} />
                Sonar Virtual DSP Mode (Live 10-Band EQ &amp; Effects on Windows Apps)
              </span>
              <button
                className={`btn small ${preset.virtual_dsp_mode ? "active" : ""}`}
                onClick={onToggleVirtualDspMode}
                disabled={!preset.virtual_dsp_mode && devices.virtual_cables.length === 0}
                title={
                  devices.virtual_cables.length === 0 && !preset.virtual_dsp_mode
                    ? "Install VB-Cable (or VoiceMeeter Potato) first, then click Refresh"
                    : preset.virtual_dsp_mode
                      ? "Disable Sonar Virtual DSP Mode and restore direct physical output"
                      : "Automatically wire virtual audio cable(s) to AudioMix's live Rust DSP chain"
                }
              >
                <Power size={10} />{" "}
                {preset.virtual_dsp_mode
                  ? "Sonar DSP: ON"
                  : devices.virtual_cables.length > 0
                    ? `Enable Sonar DSP (${devices.virtual_cables.length} Cable${devices.virtual_cables.length === 1 ? "" : "s"})`
                    : "No Virtual Cables Detected"}
              </button>
            </div>

            {devices.virtual_cables.length === 0 ? (
              <div style={{ fontSize: 11, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                Windows' built-in per-app mixer controls <b>Volume, Mute, Pan, ChatMix &amp; Ducking</b>,
                but requires a virtual audio cable to intercept waveforms for <b>live 10-band EQ, Bass Boost,
                Stereo Width &amp; Compression</b> (just like SteelSeries Sonar's virtual drivers).
                <div
                  style={{
                    marginTop: 6,
                    padding: "6px 8px",
                    borderRadius: 6,
                    background: "var(--bg-well)",
                    border: "1px solid var(--border-subtle)",
                    fontFamily: "Consolas, monospace",
                    fontSize: 10.5,
                    color: "var(--text-primary)",
                  }}
                >
                  • <b>Quick Live EQ (1–2 Free Cables):</b> Install free <b>VB-Cable</b> + <b>Hi-Fi Cable</b> (vb-audio.com/Cable)<br />
                  • <b>Full 4-Channel Free Sonar Mode:</b> Install free <b>Virtual Cables</b> (sourceforge.net/projects/virtual-cables) to create 4 virtual pairs, or add VB-Cable A+B<br />
                  • After installing, click <b>Refresh</b> above and toggle <b>Enable Sonar DSP</b>.
                </div>
              </div>
            ) : (
              <div style={{ fontSize: 11, color: "var(--text-secondary)", display: "flex", flexDirection: "column", gap: 5 }}>
                <div>
                  {preset.virtual_dsp_mode
                    ? devices.virtual_cables.length === 1
                      ? "Active (Shared Live DSP): Windows apps route through your virtual cable → live GAME 10-band EQ & DSP → physical speakers. Closing AudioMix restores your physical speakers automatically."
                      : `Active (Multi-Channel Sonar Mode): ${Math.min(4, devices.virtual_cables.length)} channels process live independent 10-band EQs & DSP before mixing to your physical output.`
                    : `Detected ${devices.virtual_cables.length} virtual cable pair${devices.virtual_cables.length === 1 ? "" : "s"} (${devices.virtual_cables.map((c) => c.label).join(", ")}). Click Enable Sonar DSP to wire live 10-band EQ automatically.`}
                </div>
                {preset.virtual_dsp_mode && (
                  <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                    {APP_CHANNELS.map((chId, i) => {
                      const sink = preset.channel_virtual_sinks?.[i];
                      if (!sink) return null;
                      return (
                        <span
                          key={chId}
                          className="dsp-chip on"
                          style={{
                            fontSize: 10,
                            padding: "2px 6px",
                            color: CHANNEL_META[chId].color,
                            borderColor: CHANNEL_META[chId].color,
                          }}
                        >
                          {CHANNEL_META[chId].label} ⇄ {sink.split("(")[0].trim()}
                        </span>
                      );
                    })}
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Output Buses */}
          <div>
            <div className="dsp-module-header" style={{ marginBottom: 8 }}>
              <span>Master Output Devices (WASAPI Shared Mode · {devices.engine_sample_rate} Hz)</span>
            </div>
            <div className="device-grid">
              <div className="dsp-module-card">
                <div style={{ display: "flex", alignItems: "center", gap: 6, color: "#38bdf8", fontWeight: 700, fontSize: 11 }}>
                  <Headphones size={13} /> PERSONAL MIX OUTPUT
                </div>
                <select
                  value={preset.personal_output_device ?? ""}
                  onChange={(e) =>
                    onSetOutputDevice("personal", e.target.value || null)
                  }
                >
                  <option value="">System Default Output</option>
                  {devices.outputs.map((d) => (
                    <option key={d.name} value={d.name}>
                      {d.is_virtual ? "[Virtual] " : ""}
                      {d.name} ({d.sample_rate} Hz)
                    </option>
                  ))}
                </select>
              </div>

              <div className="dsp-module-card">
                <div style={{ display: "flex", alignItems: "center", gap: 6, color: "#c084fc", fontWeight: 700, fontSize: 11 }}>
                  <Radio size={13} /> STREAM MIX OUTPUT (OBS / Virtual Cable)
                </div>
                <select
                  value={preset.stream_output_device ?? ""}
                  onChange={(e) =>
                    onSetOutputDevice("stream", e.target.value || null)
                  }
                >
                  <option value="">Disabled (No Secondary Bus)</option>
                  {devices.outputs.map((d) => (
                    <option key={d.name} value={d.name}>
                      {d.is_virtual ? "[Virtual] " : ""}
                      {d.name} ({d.sample_rate} Hz)
                    </option>
                  ))}
                </select>
              </div>
            </div>
          </div>

          {/* Per-Channel Playback Output Devices + Link All */}
          <div>
            <div className="dsp-module-header" style={{ marginBottom: 8 }}>
              <span>Playback Channel Output Devices (Game / Chat / Media / Aux)</span>
              <button
                className={`btn small ${preset.link_output_devices ? "active" : ""}`}
                onClick={onToggleLinkOutputs}
              >
                {preset.link_output_devices ? <Link2 size={11} /> : <Unlink size={11} />}
                {preset.link_output_devices ? "Linked All: ON" : "Linked All: OFF"}
              </button>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 8 }}>
              {APP_CHANNELS.map((id, idx) => {
                const ch = preset.channels[idx];
                const meta = CHANNEL_META[id];
                return (
                  <div key={id} className="dsp-module-card" style={{ gap: 5 }}>
                    <span style={{ fontWeight: 700, fontSize: 11, color: meta.color }}>
                      {meta.label} OUT
                    </span>
                    <select
                      value={ch.output_device ?? preset.personal_output_device ?? ""}
                      onChange={(e) =>
                        onSetChannelOutputDevice(id, e.target.value || null)
                      }
                      style={{ fontSize: 11 }}
                    >
                      <option value="">System Default Output</option>
                      {devices.outputs.map((d) => (
                        <option key={d.name} value={d.name}>
                          {d.is_virtual ? "[Virtual] " : ""}
                          {d.name}
                        </option>
                      ))}
                    </select>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Per-Channel Hardware / Virtual Audio Inputs */}
          <div>
            <div className="dsp-module-header" style={{ marginBottom: 8 }}>
              <span>Channel Input Endpoints (Mic &amp; Virtual Audio Cables with Adaptive ASRC)</span>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(5, 1fr)", gap: 8 }}>
              {CHANNEL_ORDER.map((id, idx) => {
                const ch = preset.channels[idx];
                const meta = CHANNEL_META[id];
                return (
                  <div key={id} className="dsp-module-card" style={{ gap: 5 }}>
                    <span style={{ fontWeight: 700, fontSize: 11, color: meta.color }}>
                      {meta.label}
                    </span>
                    <select
                      value={ch.input_device ?? ""}
                      onChange={(e) =>
                        onSetChannelInputDevice(id, e.target.value || null)
                      }
                      style={{ fontSize: 11 }}
                    >
                      <option value="">None / App Mix</option>
                      {devices.inputs.map((d) => (
                        <option key={d.name} value={d.name}>
                          {d.is_virtual ? "[Virtual] " : ""}
                          {d.name}
                        </option>
                      ))}
                    </select>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Windows Audio Session API (IAudioSessionManager2) App Assignment */}
          <div>
            <div className="dsp-module-header" style={{ marginBottom: 8 }}>
              <span>Running Windows Audio Apps (WASAPI IAudioSessionManager2)</span>
              <span style={{ fontSize: 10, color: "#64748b", textTransform: "none" }}>
                Assign apps to sync Personal Fader, Mute, Solo &amp; ChatMix directly
              </span>
            </div>

            {sessions.length === 0 ? (
              <div
                style={{
                  padding: 16,
                  textAlign: "center",
                  borderRadius: 8,
                  border: "1px dashed rgba(148,163,184,0.22)",
                  color: "#64748b",
                }}
              >
                No active external Windows audio sessions detected right now. Play audio in a
                game, Discord, Spotify, or browser and click Refresh.
              </div>
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                {sessions.map((s) => (
                  <div key={`${s.process_name.toLowerCase()}-${s.kind}`} className="session-row">
                    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                      <span
                        className={`status-dot ${s.is_active ? "" : "warn"}`}
                        style={{
                          opacity: s.is_active ? 1 : 0.35,
                          flexShrink: 0,
                        }}
                      />
                      <div>
                        <div style={{ fontWeight: 600, fontSize: 12 }}>
                          {s.display_name}{" "}
                          <span style={{ color: "#64748b", fontWeight: 400, fontSize: 11 }}>
                            ({s.process_name})
                          </span>
                        </div>
                        <div style={{ fontSize: 10, color: "#64748b", fontFamily: "Consolas, monospace" }}>
                          Vol: {Math.round(s.volume * 100)}% {s.muted ? "· MUTED" : ""} · Peak:{" "}
                          {Math.round(s.peak * 100)}%
                        </div>
                      </div>
                    </div>

                      <div className="route-pills">
                        {s.kind === "capture" ? (
                          <span
                            className="btn small"
                            style={{
                              background: `${CHANNEL_META.mic.color}26`,
                              borderColor: CHANNEL_META.mic.color,
                              color: CHANNEL_META.mic.color,
                              cursor: "default",
                            }}
                          >
                            MIC (CAPTURE)
                          </span>
                        ) : (
                          <>
                            {APP_CHANNELS.map((chId) => {
                              const active = s.assigned_channel === chId;
                              const col = CHANNEL_META[chId].color;
                              return (
                                <button
                                  key={chId}
                                  className="btn small"
                                  style={
                                    active
                                      ? {
                                          background: `${col}26`,
                                          borderColor: col,
                                          color: col,
                                        }
                                      : undefined
                                  }
                                  onClick={() =>
                                    onAssignApp(s.process_name, active ? null : chId)
                                  }
                                >
                                  {CHANNEL_META[chId].label}
                                </button>
                              );
                            })}
                            <button
                              className={`btn small ${
                                hiddenSet.has(s.process_name.toLowerCase()) ? "active" : ""
                              }`}
                              onClick={() =>
                                onSetAppHidden(
                                  s.process_name,
                                  !hiddenSet.has(s.process_name.toLowerCase())
                                )
                              }
                              title={
                                hiddenSet.has(s.process_name.toLowerCase())
                                  ? "Unhide app in Apps to be routed"
                                  : "Hide app from Apps to be routed"
                              }
                            >
                              {hiddenSet.has(s.process_name.toLowerCase()) ? (
                                <Eye size={11} />
                              ) : (
                                <EyeOff size={11} />
                              )}
                            </button>
                          </>
                        )}
                      </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          {preset.hidden_apps.length > 0 && (
            <div>
              <div className="dsp-module-header" style={{ marginBottom: 8 }}>
                <span>Hidden Apps (Excluded from "Apps to be routed")</span>
                <span style={{ fontSize: 10, color: "#64748b", textTransform: "none" }}>
                  Click an app to restore it to the unassigned tray
                </span>
              </div>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                {preset.hidden_apps.map((proc) => (
                  <button
                    key={proc}
                    className="btn small"
                    onClick={() => onSetAppHidden(proc, false)}
                    title={`Restore ${proc} to Apps to be routed`}
                  >
                    <Eye size={11} /> {proc}
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* Auto-Ducking (Voice Priority) Settings */}
          <div className="dsp-module-card" style={{ gap: 8 }}>
            <div className="dsp-module-header">
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <AudioLines size={13} color="var(--accent-personal)" />
                Auto-Ducking (Voice Priority)
              </span>
              <button
                className={`btn small ${duck.enabled ? "active" : ""}`}
                onClick={() => onSetDucking({ ...duck, enabled: !duck.enabled })}
              >
                <Power size={10} /> {duck.enabled ? "ON" : "OFF"}
              </button>
            </div>

            <div
              style={{
                display: "grid",
                gridTemplateColumns: "1fr 1fr",
                gap: 10,
                fontSize: 11.5,
              }}
            >
              <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                <span style={{ color: "var(--text-muted)", fontWeight: 600 }}>Triggers:</span>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={duck.trigger_chat}
                    onChange={(e) =>
                      onSetDucking({ ...duck, trigger_chat: e.target.checked })
                    }
                  />
                  CHAT
                </label>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={duck.trigger_mic}
                    onChange={(e) =>
                      onSetDucking({ ...duck, trigger_mic: e.target.checked })
                    }
                  />
                  MIC
                </label>
              </div>

              <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                <span style={{ color: "var(--text-muted)", fontWeight: 600 }}>Duck Targets:</span>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={duck.target_media}
                    onChange={(e) =>
                      onSetDucking({ ...duck, target_media: e.target.checked })
                    }
                  />
                  MEDIA
                </label>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={duck.target_game}
                    onChange={(e) =>
                      onSetDucking({ ...duck, target_game: e.target.checked })
                    }
                  />
                  GAME
                </label>
              </div>
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 10 }}>
              <div className="param-row">
                <div className="param-label">
                  <span>Voice Threshold</span>
                  <span>{duck.threshold_db.toFixed(0)} dBFS</span>
                </div>
                <input
                  type="range"
                  min={-54}
                  max={-12}
                  step={1}
                  value={duck.threshold_db}
                  onChange={(e) =>
                    onSetDucking({ ...duck, threshold_db: parseFloat(e.target.value) })
                  }
                />
              </div>
              <div className="param-row">
                <div className="param-label">
                  <span>Duck Amount</span>
                  <span>{duck.reduction_db.toFixed(0)} dB</span>
                </div>
                <input
                  type="range"
                  min={-24}
                  max={-3}
                  step={1}
                  value={duck.reduction_db}
                  onChange={(e) =>
                    onSetDucking({ ...duck, reduction_db: parseFloat(e.target.value) })
                  }
                />
              </div>
              <div className="param-row">
                <div className="param-label">
                  <span>Ping Filter</span>
                  <span>{(duck.min_trigger_ms ?? 150).toFixed(0)} ms</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={500}
                  step={25}
                  value={duck.min_trigger_ms ?? 150}
                  onChange={(e) =>
                    onSetDucking({ ...duck, min_trigger_ms: parseFloat(e.target.value) })
                  }
                  title="Minimum sustained voice duration before ducking engages (ignores brief notification pings)"
                />
              </div>
              <div className="param-row">
                <div className="param-label">
                  <span>Hold / Release</span>
                  <span>{duck.release_ms.toFixed(0)} ms</span>
                </div>
                <input
                  type="range"
                  min={150}
                  max={2000}
                  step={50}
                  value={duck.release_ms}
                  onChange={(e) =>
                    onSetDucking({ ...duck, release_ms: parseFloat(e.target.value) })
                  }
                />
              </div>
            </div>
          </div>

          {/* Full Settings Backup & Restore */}
          <div className="dsp-module-card" style={{ gap: 6 }}>
            <div className="dsp-module-header">
              <span>Full Settings Backup &amp; Restore</span>
              <div style={{ display: "flex", gap: 6 }}>
                <button className="btn small" onClick={onExportFullBackup}>
                  <Download size={11} /> Export Full Backup
                </button>
                <button
                  className="btn small active"
                  onClick={() => backupInputRef.current?.click()}
                >
                  <Upload size={11} /> Restore Backup
                </button>
                <input
                  ref={backupInputRef}
                  type="file"
                  accept=".json,application/json"
                  style={{ display: "none" }}
                  onChange={handleBackupFile}
                />
              </div>
            </div>
            <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
              Exports or restores your active mixer session, all saved user presets, app routes,
              hidden apps, auto-ducking rules, console theme, and custom colors in one portable file.
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
