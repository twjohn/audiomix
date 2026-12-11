import React from "react";
import { Cable, Eye, EyeOff, Headphones, Link2, Radio, RefreshCw, Unlink, Waves, X } from "lucide-react";
import {
  AppAudioSession,
  AudioDeviceList,
  BusId,
  CHANNEL_META,
  CHANNEL_ORDER,
  ChannelId,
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
}) => {
  const hiddenSet = new Set(preset.hidden_apps.map((h) => h.toLowerCase()));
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
        </div>
      </div>
    </div>
  );
};
