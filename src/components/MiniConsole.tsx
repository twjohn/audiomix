import React, { useEffect, useState } from "react";
import {
  AudioLines,
  GripHorizontal,
  Headphones,
  Keyboard,
  Maximize2,
  Mic,
  MicOff,
  Pin,
  PinOff,
  SlidersHorizontal,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import {
  AppAudioSession,
  AudioDeviceInfo,
  CHANNEL_META,
  ChannelId,
  faderToDb,
  formatDb,
  formatLufs,
  HardwareMicStatus,
  MeterFrame,
  MixerPreset,
} from "../types/mixer";
import { CustomColorConfig, resolveChannelColor } from "../themes";
import { MeterCanvas } from "./MeterCanvas";

interface MiniConsoleProps {
  preset: MixerPreset;
  sessions: AppAudioSession[];
  outputDevices: AudioDeviceInfo[];
  micHwStatus: HardwareMicStatus;
  customColors: CustomColorConfig;
  pinned: boolean;
  meterRef: React.MutableRefObject<MeterFrame>;
  onExitMiniMode: () => void;
  onDismissOverlay: () => void;
  onStartDrag: () => void;
  onTogglePin: () => void;
  onToggleMicMute: () => void;
  onToggleMasterMute: () => void;
  onToggleDucking: () => void;
  onMasterFader: (fader: number) => void;
  onChatMix: (value: number) => void;
  onChannelFader: (channel: ChannelId, fader: number) => void;
  onChannelMute: (channel: ChannelId, muted: boolean) => void;
  onChannelSolo: (channel: ChannelId, solo: boolean) => void;
  onAssignApp: (processName: string, channel: ChannelId | null) => void;
  onOutputDeviceChange: (device: string | null) => void;
}

const ROUTE_TARGETS: { id: ChannelId; short: string }[] = [
  { id: "game", short: "G" },
  { id: "chat", short: "C" },
  { id: "media", short: "M" },
  { id: "aux", short: "A" },
];

export const MiniConsole: React.FC<MiniConsoleProps> = ({
  preset,
  sessions,
  outputDevices,
  micHwStatus,
  customColors,
  pinned,
  meterRef,
  onExitMiniMode,
  onDismissOverlay,
  onStartDrag,
  onTogglePin,
  onToggleMicMute,
  onToggleMasterMute,
  onToggleDucking,
  onMasterFader,
  onChatMix,
  onChannelFader,
  onChannelMute,
  onChannelSolo,
  onAssignApp,
  onOutputDeviceChange,
}) => {
  const [live, setLive] = useState({
    lufs: -96,
    duckingActive: false,
    duckingDb: 0,
  });

  useEffect(() => {
    const id = window.setInterval(() => {
      const m = meterRef.current;
      setLive({
        lufs: m.master_lufs,
        duckingActive: m.ducking_active,
        duckingDb: m.ducking_db,
      });
    }, 140);
    return () => window.clearInterval(id);
  }, [meterRef]);

  // Press Escape to dismiss the quick overlay straight back to the system tray
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onDismissOverlay();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onDismissOverlay]);

  const lufsColor =
    live.lufs <= -69.5
      ? "var(--text-muted)"
      : live.lufs > -9
        ? "#f43f5e"
        : live.lufs > -12
          ? "#fbbf24"
          : live.lufs >= -20
            ? "#34d399"
            : "var(--text-secondary)";

  const chatPct = Math.round(((preset.chatmix + 1) / 2) * 100);
  const gamePct = 100 - chatPct;
  const hiddenSet = new Set(preset.hidden_apps.map((h) => h.toLowerCase()));
  const unassignedSessions = sessions.filter(
    (s) =>
      s.kind === "playback" &&
      s.assigned_channel === null &&
      !hiddenSet.has(s.process_name.toLowerCase())
  );
  const hotkeyLabel =
    preset.overlay_hotkey &&
    !["none", "off", "disabled"].includes(preset.overlay_hotkey.toLowerCase())
      ? preset.overlay_hotkey
      : null;

  return (
    <div className="mini-shell">
      {/* Frameless Draggable HUD Header Bar */}
      <div
        className="mini-header"
        data-tauri-drag-region
        onMouseDown={(e) => {
          if (e.button === 0 && !(e.target as HTMLElement).closest("button")) {
            onStartDrag();
          }
        }}
        title="Drag to reposition overlay anywhere on screen"
      >
        <div
          style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}
          data-tauri-drag-region
        >
          <GripHorizontal size={12} color="var(--text-muted)" style={{ flexShrink: 0 }} />
          <div className="brand-mark" style={{ width: 20, height: 20, borderRadius: 5 }}>
            <SlidersHorizontal size={11} color="#ffffff" />
          </div>
          <span style={{ fontWeight: 700, fontSize: 11.5, letterSpacing: "0.06em" }}>
            AUDIOMIX
          </span>
          <span className="mini-preset-tag" title={`Active preset: ${preset.name}`}>
            {preset.name}
          </span>
          {hotkeyLabel && (
            <span
              className="mini-hotkey-badge"
              title={`Press ${hotkeyLabel} anywhere to toggle this HUD · Esc or click outside to hide`}
            >
              <Keyboard size={9} /> {hotkeyLabel}
            </span>
          )}
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 4, flexShrink: 0 }}>
          <span
            className="lufs-badge"
            style={{ color: lufsColor, fontSize: 9.5 }}
            title="Master Short-Term Loudness (ITU-R BS.1770-4)"
          >
            {formatLufs(live.lufs)}
          </span>
          <button
            className={`btn small ${pinned ? "active" : ""}`}
            onClick={onTogglePin}
            title={
              pinned
                ? "Pinned over game (click to unpin and auto-hide when clicking back into your game)"
                : "Auto-hides when you click outside (click to pin HUD over your game like Game Bar)"
            }
          >
            {pinned ? <Pin size={11} /> : <PinOff size={11} />}
          </button>
          <button
            className="btn small"
            onClick={onExitMiniMode}
            title="Expand back to full mixing console"
          >
            <Maximize2 size={11} /> Full
          </button>
          <button
            className="btn small"
            onClick={onDismissOverlay}
            title="Hide overlay to system tray (Esc)"
          >
            <X size={11} />
          </button>
        </div>
      </div>

      {/* Scrollable 5-Channel Quick Mixer Deck (Channels + Routed Apps + Volume + Live VU + Mute/Solo) */}
      <div className="mini-channels-list">
        {preset.channels.map((ch, idx) => {
          const meta = CHANNEL_META[ch.id];
          const chColor = resolveChannelColor(ch.id, customColors).color;
          const isMic = ch.id === "mic";
          const chApps = sessions.filter((s) => s.assigned_channel === ch.id);
          const dbText = formatDb(faderToDb(ch.personal_fader));

          return (
            <div
              key={ch.id}
              className="mini-ch-card"
              style={{ "--ch-color": chColor } as React.CSSProperties}
            >
              <div className="mini-ch-accent" />
              <div className="mini-ch-body">
                {/* Top Line: Channel Name + Routed Apps + dB + Mute/Solo */}
                <div className="mini-ch-top">
                  <div className="mini-ch-title-apps">
                    <span className="mini-ch-name" style={{ color: chColor }}>
                      {meta.label}
                    </span>
                    <div className="mini-ch-apps">
                      {chApps.length === 0 ? (
                        <span className="mini-ch-empty">
                          {isMic ? micHwStatus.device_name.slice(0, 26) : "No apps"}
                        </span>
                      ) : (
                        chApps.map((app) => (
                          <span
                            key={`${app.process_name}-${app.kind}`}
                            className="mini-app-chip"
                            title={
                              app.kind === "playback"
                                ? `${app.display_name} (${app.process_name})`
                                : `${app.display_name} (using mic)`
                            }
                          >
                            <span
                              className="mini-app-dot"
                              style={{ background: app.is_active ? chColor : "var(--text-muted)" }}
                            />
                            <span className="mini-app-label">{app.display_name}</span>
                            {app.kind === "playback" && (
                              <button
                                className="mini-app-x"
                                onClick={() => onAssignApp(app.process_name, null)}
                                title={`Remove ${app.display_name} from ${meta.label}`}
                              >
                                ×
                              </button>
                            )}
                          </span>
                        ))
                      )}
                    </div>
                  </div>

                  <div className="mini-ch-actions">
                    <span className="mini-ch-db">{dbText}</span>
                    {isMic ? (
                      <>
                        <button
                          className={`led-btn mini-led ${micHwStatus.muted ? "muted" : ""}`}
                          onClick={onToggleMicMute}
                          title={`Toggle hardware mute on ${micHwStatus.device_name}`}
                        >
                          {micHwStatus.muted ? <MicOff size={10} /> : <Mic size={10} />}
                          {micHwStatus.muted ? "MUTED" : "MIC"}
                        </button>
                        <button
                          className={`led-btn mini-led ${!ch.personal_mute ? "active" : ""}`}
                          onClick={() => onChannelMute("mic", !ch.personal_mute)}
                          title="Toggle live mic headphone monitoring (MON)"
                        >
                          MON
                        </button>
                      </>
                    ) : (
                      <>
                        <button
                          className={`led-btn mini-led ${ch.personal_mute ? "muted" : ""}`}
                          onClick={() => onChannelMute(ch.id, !ch.personal_mute)}
                          title={`Mute / unmute ${meta.label}`}
                        >
                          {ch.personal_mute ? <VolumeX size={10} /> : <Volume2 size={10} />}
                          {ch.personal_mute ? "MUTED" : "MUTE"}
                        </button>
                        <button
                          className={`led-btn mini-led ${ch.solo ? "solo" : ""}`}
                          onClick={() => onChannelSolo(ch.id, !ch.solo)}
                          title={`Solo ${meta.label}`}
                        >
                          S
                        </button>
                      </>
                    )}
                  </div>
                </div>

                {/* Bottom Line: Full-Width Horizontal Fader + Compact Live Stereo VU */}
                <div className="mini-ch-fader-row">
                  <div className="horizontal-fader-wrap" style={{ height: 18 }}>
                    <div className="h-fader-track-bg" />
                    <div className="h-fader-unity-mark" title="0 dB Unity" />
                    <input
                      type="range"
                      min={0}
                      max={1}
                      step={0.005}
                      value={ch.personal_fader}
                      onChange={(e) =>
                        onChannelFader(ch.id, parseFloat(e.target.value))
                      }
                      onWheel={(e) => {
                        e.preventDefault();
                        const delta = e.deltaY < 0 ? 0.025 : -0.025;
                        const next = Math.max(
                          0,
                          Math.min(1, Math.round((ch.personal_fader + delta) * 200) / 200)
                        );
                        onChannelFader(ch.id, next);
                      }}
                      onDoubleClick={() => onChannelFader(ch.id, 0.75)}
                      className="horizontal-fader mini-h-fader"
                      title={`${meta.label} volume · Scroll to fine-tune · Double-click for 0.0 dB`}
                    />
                  </div>
                  <div style={{ width: 96, flexShrink: 0 }}>
                    <MeterCanvas
                      meterRef={meterRef}
                      selector={(frame) => frame.channels[idx]}
                      orientation="horizontal"
                      height={11}
                      accentColor={chColor}
                    />
                  </div>
                </div>
              </div>
            </div>
          );
        })}

        {/* Quick-Assign Unassigned Playback Apps (appears only if unrouted apps are running) */}
        {unassignedSessions.length > 0 && (
          <div className="mini-unassigned-strip">
            <span className="mini-unassigned-title">Unrouted Apps</span>
            <div className="mini-unassigned-list">
              {unassignedSessions.map((app) => (
                <div key={app.process_name} className="mini-unassigned-item">
                  <span className="mini-app-label" title={app.process_name}>
                    {app.display_name}
                  </span>
                  <div className="mini-quick-route-btns">
                    {ROUTE_TARGETS.map((t) => {
                      const col = resolveChannelColor(t.id, customColors).color;
                      return (
                        <button
                          key={t.id}
                          className="mini-route-btn"
                          style={{ color: col, borderColor: `${col}55` }}
                          onClick={() => onAssignApp(app.process_name, t.id)}
                          title={`Route ${app.display_name} to ${CHANNEL_META[t.id].label}`}
                        >
                          {t.short}
                        </button>
                      );
                    })}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>

      {/* Bottom Master Controls + ChatMix + Output Switcher */}
      <div className="mini-footer-block">
        <div className="mini-actions-row">
          <button
            className={`led-btn ${preset.personal_master_mute ? "muted" : ""}`}
            onClick={onToggleMasterMute}
            title="Mute / unmute Master Personal output"
          >
            {preset.personal_master_mute ? <VolumeX size={11} /> : <Headphones size={11} />}
            {preset.personal_master_mute ? "MUTED" : "MASTER"}
          </button>

          <button
            className={`btn small ${
              live.duckingActive
                ? "ducking-live"
                : preset.ducking.enabled
                  ? "active"
                  : ""
            }`}
            onClick={onToggleDucking}
            title="Toggle Auto-Ducking (Voice Priority)"
          >
            <AudioLines size={11} />
            {live.duckingActive
              ? `DUCK ${live.duckingDb.toFixed(0)}dB`
              : preset.ducking.enabled
                ? "DUCK ON"
                : "DUCK"}
          </button>

          <select
            className="mini-device-select"
            style={{ gridColumn: "span 2" }}
            value={preset.personal_output_device ?? ""}
            onChange={(e) => onOutputDeviceChange(e.target.value || null)}
            title="Switch active output device"
          >
            <option value="">System Default Output</option>
            {outputDevices
              .filter((d) => !(preset.native_virtual_speakers || preset.virtual_dsp_mode) || !d.is_virtual)
              .map((d) => (
                <option key={d.name} value={d.name}>
                  {d.name}
                </option>
              ))}
          </select>
        </div>

        <div className="mini-sliders-row">
          <div className="mini-slider-box">
            <div className="param-label">
              <span style={{ color: "var(--accent-personal)", fontWeight: 700 }}>MASTER VOL</span>
              <span>{formatDb(faderToDb(preset.personal_master_fader))}</span>
            </div>
            <input
              type="range"
              min={0}
              max={1}
              step={0.005}
              value={preset.personal_master_fader}
              onChange={(e) => onMasterFader(parseFloat(e.target.value))}
              onWheel={(e) => {
                e.preventDefault();
                const delta = e.deltaY < 0 ? 0.025 : -0.025;
                const next = Math.max(
                  0,
                  Math.min(1, Math.round((preset.personal_master_fader + delta) * 200) / 200)
                );
                onMasterFader(next);
              }}
              onDoubleClick={() => onMasterFader(0.75)}
              title="Scroll to fine-tune · Double-click to reset to 0.0 dB"
            />
          </div>

          <div className="mini-slider-box">
            <div className="param-label">
              <span style={{ color: "#22d3ee", fontWeight: 700 }}>GAME {gamePct}%</span>
              <span style={{ color: "#a78bfa", fontWeight: 700 }}>CHAT {chatPct}%</span>
            </div>
            <input
              type="range"
              min={-1}
              max={1}
              step={0.01}
              value={preset.chatmix}
              onChange={(e) => onChatMix(parseFloat(e.target.value))}
              onWheel={(e) => {
                e.preventDefault();
                const step = e.deltaY < 0 ? 0.05 : -0.05;
                const next = Math.max(
                  -1,
                  Math.min(1, Math.round((preset.chatmix + step) * 100) / 100)
                );
                onChatMix(next);
              }}
              onDoubleClick={() => onChatMix(0)}
              title="ChatMix Crossfader · Scroll to nudge · Double-click to center (50/50)"
            />
          </div>
        </div>
      </div>
    </div>
  );
};
