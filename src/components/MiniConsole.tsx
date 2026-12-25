import React, { useEffect, useState } from "react";
import {
  ArrowLeftRight,
  AudioLines,
  Eye,
  GripHorizontal,
  Headphones,
  Keyboard,
  Maximize2,
  Mic,
  MicOff,
  Pin,
  PinOff,
  SlidersHorizontal,
  Speaker,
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
  shortDeviceLabel,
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
  onToggleQuickOutput: () => void;
}

const ROUTE_TARGETS: { id: ChannelId; short: string }[] = [
  { id: "game", short: "G" },
  { id: "chat", short: "C" },
  { id: "media", short: "M" },
  { id: "aux", short: "A" },
];

const HUD_OPACITY_KEY = "audiomix-hud-bg-opacity";

function loadHudOpacity(): number {
  try {
    const raw = window.localStorage.getItem(HUD_OPACITY_KEY);
    if (raw) {
      const n = parseFloat(raw);
      if (Number.isFinite(n) && n >= 0.2 && n <= 0.9) return n;
    }
  } catch {
    // ignore
  }
  return 0.48;
}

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
  onToggleQuickOutput,
}) => {
  const [live, setLive] = useState({
    lufs: -96,
    duckingActive: false,
    duckingDb: 0,
  });
  const [bgAlpha, setBgAlpha] = useState<number>(() => loadHudOpacity());

  useEffect(() => {
    const id = window.setInterval(() => {
      if (document.hidden) return;
      const m = meterRef.current;
      const nextLufs = Math.round(m.master_lufs * 10) / 10;
      const nextDuckDb = Math.round(m.ducking_db);
      setLive((prev) =>
        prev.lufs === nextLufs &&
        prev.duckingActive === m.ducking_active &&
        prev.duckingDb === nextDuckDb
          ? prev
          : {
              lufs: nextLufs,
              duckingActive: m.ducking_active,
              duckingDb: nextDuckDb,
            }
      );
    }, 200);
    return () => window.clearInterval(id);
  }, [meterRef]);

  // Press Escape to dismiss the Game Bar HUD straight back into your game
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

  const handleAlphaChange = (val: number) => {
    const clamped = Math.max(0.2, Math.min(0.9, val));
    setBgAlpha(clamped);
    try {
      window.localStorage.setItem(HUD_OPACITY_KEY, String(clamped));
    } catch {
      // ignore
    }
  };

  const lufsColor =
    live.lufs <= -69.5
      ? "rgba(203, 213, 225, 0.72)"
      : live.lufs > -9
        ? "#fb7185"
        : live.lufs > -12
          ? "#fbbf24"
          : live.lufs >= -20
            ? "#34d399"
            : "#e2e8f0";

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

  const curOut = preset.personal_output_device;
  const quickA = preset.quick_output_a ?? null;
  const quickB = preset.quick_output_b ?? null;
  const quickConfigured = Boolean(quickA && quickB);
  const isOnOutputB =
    Boolean(quickB) && curOut?.toLowerCase() === quickB?.toLowerCase();
  const nextQuickTarget = isOnOutputB ? quickA : quickB;
  const quickSwitchTooltip = quickConfigured
    ? `1-Click Output Switch: "${curOut ?? "Default"}" → switch to "${nextQuickTarget}"`
    : "1-Click Output Switch (A ↔ B): flip between your two favorite playback outputs";

  const hudStyle = { "--hud-alpha": bgAlpha } as React.CSSProperties;

  const mixerWidget = (
    <div
      className={`hud-widget ${pinned ? "pinned-fill" : ""}`}
      style={hudStyle}
      onClick={(e) => e.stopPropagation()}
    >
      {/* Widget Header (Draggable when pinned over game) */}
      <div
        className={`hud-widget-header ${pinned ? "draggable" : ""}`}
        data-tauri-drag-region={pinned ? true : undefined}
        onMouseDown={(e) => {
          if (
            pinned &&
            e.button === 0 &&
            !(e.target as HTMLElement).closest("button, input, select")
          ) {
            onStartDrag();
          }
        }}
        title={pinned ? "Drag to reposition pinned widget anywhere over your game" : undefined}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
          {pinned && (
            <GripHorizontal size={12} color="rgba(203, 213, 225, 0.7)" style={{ flexShrink: 0 }} />
          )}
          <div className="brand-mark" style={{ width: 19, height: 19, borderRadius: 5 }}>
            <SlidersHorizontal size={10} color="#ffffff" />
          </div>
          <span className="hud-title">AUDIO MIXER</span>
          <span className="hud-chip" title={`Active preset: ${preset.name}`}>
            {preset.name}
          </span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 5, flexShrink: 0 }}>
          <label
            className="hud-opacity-control"
            title={`HUD Background Opacity: ${Math.round(bgAlpha * 100)}% (controls stay 100% sharp)`}
          >
            <Eye size={10} />
            <input
              type="range"
              min={0.2}
              max={0.88}
              step={0.02}
              value={bgAlpha}
              onChange={(e) => handleAlphaChange(parseFloat(e.target.value))}
            />
          </label>

          {pinned && (
            <>
              <span
                className="lufs-badge hud-lufs"
                style={{ color: lufsColor }}
                title="Master Short-Term Loudness (ITU-R BS.1770-4)"
              >
                {formatLufs(live.lufs)}
              </span>
              <button
                className="btn small hud-btn active"
                onClick={onTogglePin}
                title="Unpin widget (returns to full Game Bar overlay)"
              >
                <Pin size={10} />
              </button>
              <button
                className="btn small hud-btn"
                onClick={onExitMiniMode}
                title="Expand to full mixing console"
              >
                <Maximize2 size={10} />
              </button>
              <button
                className="btn small hud-btn"
                onClick={onDismissOverlay}
                title="Hide overlay (Esc)"
              >
                <X size={10} />
              </button>
            </>
          )}
        </div>
      </div>

      {/* 5 Channel Frosted-Glass Strips (Channels + Active Apps + Volume + Live VU + Mute/Solo) */}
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
              className="hud-ch-card"
              style={{ "--ch-color": chColor } as React.CSSProperties}
            >
              <div className="mini-ch-accent" />
              <div className="mini-ch-body">
                <div className="mini-ch-top">
                  <div className="mini-ch-title-apps">
                    <span className="mini-ch-name" style={{ color: chColor }}>
                      {meta.label}
                    </span>
                    <div className="mini-ch-apps">
                      {chApps.length === 0 ? (
                        <span className="hud-empty-text">
                          {isMic ? micHwStatus.device_name.slice(0, 26) : "No active apps"}
                        </span>
                      ) : (
                        chApps.map((app) => (
                          <span
                            key={`${app.process_name}-${app.kind}`}
                            className="hud-app-chip"
                            title={
                              app.kind === "playback"
                                ? `${app.display_name} (${app.process_name})`
                                : `${app.display_name} (using mic)`
                            }
                          >
                            <span
                              className="mini-app-dot"
                              style={{ background: app.is_active ? chColor : "#64748b" }}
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
                    <span className="hud-db">{dbText}</span>
                    {isMic ? (
                      <>
                        <button
                          className={`led-btn mini-led hud-led ${micHwStatus.muted ? "muted" : ""}`}
                          onClick={onToggleMicMute}
                          title={`Toggle hardware mute on ${micHwStatus.device_name}`}
                        >
                          {micHwStatus.muted ? <MicOff size={10} /> : <Mic size={10} />}
                          {micHwStatus.muted ? "MUTED" : "MIC"}
                        </button>
                        <button
                          className={`led-btn mini-led hud-led ${!ch.personal_mute ? "active" : ""}`}
                          onClick={() => onChannelMute("mic", !ch.personal_mute)}
                          title="Toggle live mic headphone monitoring (MON)"
                        >
                          MON
                        </button>
                      </>
                    ) : (
                      <>
                        <button
                          className={`led-btn mini-led hud-led ${ch.personal_mute ? "muted" : ""}`}
                          onClick={() => onChannelMute(ch.id, !ch.personal_mute)}
                          title={`Mute / unmute ${meta.label}`}
                        >
                          {ch.personal_mute ? <VolumeX size={10} /> : <Volume2 size={10} />}
                          {ch.personal_mute ? "MUTED" : "MUTE"}
                        </button>
                        <button
                          className={`led-btn mini-led hud-led ${ch.solo ? "solo" : ""}`}
                          onClick={() => onChannelSolo(ch.id, !ch.solo)}
                          title={`Solo ${meta.label}`}
                        >
                          S
                        </button>
                      </>
                    )}
                  </div>
                </div>

                <div className="mini-ch-fader-row">
                  <div className="horizontal-fader-wrap" style={{ height: 18 }}>
                    <div className="h-fader-track-bg hud-track" />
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
                  <div style={{ width: 92, flexShrink: 0 }}>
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

        {/* Quick-Assign Unrouted Apps */}
        {unassignedSessions.length > 0 && (
          <div className="hud-unassigned-strip">
            <span className="mini-unassigned-title">Unrouted Apps — Quick Assign</span>
            <div className="mini-unassigned-list">
              {unassignedSessions.map((app) => (
                <div key={app.process_name} className="hud-unassigned-item">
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
                          style={{ color: col, borderColor: `${col}77` }}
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

      {/* Bottom Master Volume, ChatMix & Output Switcher */}
      <div className="hud-footer-block">
        {pinned && (
          <div className="mini-actions-row">
            <button
              className={`led-btn hud-led ${preset.personal_master_mute ? "muted" : ""}`}
              onClick={onToggleMasterMute}
              title="Mute / unmute Master Personal output"
            >
              {preset.personal_master_mute ? <VolumeX size={11} /> : <Headphones size={11} />}
              {preset.personal_master_mute ? "MUTED" : "MASTER"}
            </button>

            <button
              className={`btn small hud-btn ${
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

            <button
              className={`btn small hud-btn topbar-output-btn ${quickConfigured ? "configured" : ""}`}
              onClick={onToggleQuickOutput}
              title={quickSwitchTooltip}
            >
              {isOnOutputB ? <Speaker size={11} /> : <Headphones size={11} />}
              <ArrowLeftRight size={10} />
            </button>

            <select
              className="mini-device-select hud-select"
              value={preset.personal_output_device ?? ""}
              onChange={(e) => onOutputDeviceChange(e.target.value || null)}
              title="Switch active output device"
            >
              <option value="">System Default Output</option>
              {outputDevices
                .filter(
                  (d) => !(preset.native_virtual_speakers || preset.virtual_dsp_mode) || !d.is_virtual
                )
                .map((d) => (
                  <option key={d.name} value={d.name}>
                    {d.name}
                  </option>
                ))}
            </select>
          </div>
        )}

        <div className="mini-sliders-row">
          <div className="hud-slider-box">
            <div className="param-label">
              <span style={{ color: "#38bdf8", fontWeight: 700 }}>MASTER VOL</span>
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

          <div className="hud-slider-box">
            <div className="param-label">
              <span style={{ color: "#22d3ee", fontWeight: 700 }}>GAME {gamePct}%</span>
              <span style={{ color: "#c084fc", fontWeight: 700 }}>CHAT {chatPct}%</span>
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

  // Pinned Mode: compact floating translucent widget over game (zero scrim)
  if (pinned) {
    return (
      <div className="hud-pinned-root" style={hudStyle}>
        {mixerWidget}
      </div>
    );
  }

  // Unpinned Mode (Default on Ctrl+Alt+M): True Xbox Game Bar Full-Screen Translucent HUD Overlay
  return (
    <div
      className="hud-backdrop"
      style={hudStyle}
      onClick={onDismissOverlay}
    >
      {/* Top-Center Floating Game Bar Command Pill */}
      <div className="hud-topbar-pill" onClick={(e) => e.stopPropagation()}>
        <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
          <div className="brand-mark" style={{ width: 22, height: 22, borderRadius: 6 }}>
            <SlidersHorizontal size={12} color="#ffffff" />
          </div>
          <span className="hud-title" style={{ fontSize: 12 }}>
            AUDIOMIX HUD
          </span>
          {hotkeyLabel && (
            <span className="mini-hotkey-badge">
              <Keyboard size={9} /> {hotkeyLabel}
            </span>
          )}
        </div>

        <div className="hud-topbar-divider" />

        <button
          className={`led-btn hud-led ${preset.personal_master_mute ? "muted" : ""}`}
          onClick={onToggleMasterMute}
          title="Mute / unmute Master Personal output"
        >
          {preset.personal_master_mute ? <VolumeX size={11} /> : <Headphones size={11} />}
          {preset.personal_master_mute ? "MUTED" : "MASTER"}
        </button>

        <button
          className={`btn small hud-btn ${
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

        <button
          className={`btn small hud-btn topbar-output-btn ${quickConfigured ? "configured" : ""}`}
          onClick={onToggleQuickOutput}
          title={quickSwitchTooltip}
        >
          {isOnOutputB ? <Speaker size={11} /> : <Headphones size={11} />}
          <span className="topbar-output-label">
            {quickConfigured ? shortDeviceLabel(curOut, 15) : "A ↔ B"}
          </span>
          <ArrowLeftRight size={10} style={{ opacity: 0.75 }} />
        </button>

        <select
          className="mini-device-select hud-select"
          style={{ width: 160 }}
          value={preset.personal_output_device ?? ""}
          onChange={(e) => onOutputDeviceChange(e.target.value || null)}
          title="Switch active output device"
        >
          <option value="">System Default Output</option>
          {outputDevices
            .filter(
              (d) => !(preset.native_virtual_speakers || preset.virtual_dsp_mode) || !d.is_virtual
            )
            .map((d) => (
              <option key={d.name} value={d.name}>
                {d.name}
              </option>
            ))}
        </select>

        <span
          className="lufs-badge hud-lufs"
          style={{ color: lufsColor }}
          title="Master Short-Term Loudness (ITU-R BS.1770-4)"
        >
          {formatLufs(live.lufs)}
        </span>

        <div className="hud-topbar-divider" />

        <button
          className="btn small hud-btn"
          onClick={onTogglePin}
          title="Pin mixer widget over your game (like Xbox Game Bar Pin)"
        >
          <PinOff size={11} /> Pin
        </button>

        <button
          className="btn small hud-btn"
          onClick={onExitMiniMode}
          title="Open full AudioMix DSP Console"
        >
          <Maximize2 size={11} /> Full
        </button>

        <button
          className="btn small hud-btn"
          onClick={onDismissOverlay}
          title="Close overlay (Esc or click outside)"
        >
          <X size={11} />
        </button>
      </div>

      {/* Floating Frosted-Glass Mixer Widget */}
      <div className="hud-stage">{mixerWidget}</div>

      <div className="hud-dismiss-hint">
        Click anywhere outside, press <b>Esc</b>, or press <b>{hotkeyLabel ?? "shortcut"}</b> to return to your game
      </div>
    </div>
  );
};
