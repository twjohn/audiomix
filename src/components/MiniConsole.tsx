import React, { useEffect, useState } from "react";
import {
  AudioLines,
  Headphones,
  Maximize2,
  Mic,
  MicOff,
  Pin,
  PinOff,
  SlidersHorizontal,
  VolumeX,
} from "lucide-react";
import {
  AudioDeviceInfo,
  faderToDb,
  formatDb,
  formatLufs,
  HardwareMicStatus,
  MeterFrame,
  MixerPreset,
} from "../types/mixer";

interface MiniConsoleProps {
  preset: MixerPreset;
  outputDevices: AudioDeviceInfo[];
  micHwStatus: HardwareMicStatus;
  pinned: boolean;
  meterRef: React.MutableRefObject<MeterFrame>;
  onExitMiniMode: () => void;
  onTogglePin: () => void;
  onToggleMicMute: () => void;
  onToggleMasterMute: () => void;
  onToggleDucking: () => void;
  onMasterFader: (fader: number) => void;
  onChatMix: (value: number) => void;
  onOutputDeviceChange: (device: string | null) => void;
}

export const MiniConsole: React.FC<MiniConsoleProps> = ({
  preset,
  outputDevices,
  micHwStatus,
  pinned,
  meterRef,
  onExitMiniMode,
  onTogglePin,
  onToggleMicMute,
  onToggleMasterMute,
  onToggleDucking,
  onMasterFader,
  onChatMix,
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

  return (
    <div className="mini-shell">
      {/* Row 1: Header + Pin + Expand */}
      <div className="mini-header">
        <div style={{ display: "flex", alignItems: "center", gap: 7, minWidth: 0 }}>
          <div className="brand-mark" style={{ width: 20, height: 20, borderRadius: 5 }}>
            <SlidersHorizontal size={11} color="#ffffff" />
          </div>
          <span style={{ fontWeight: 700, fontSize: 11.5, letterSpacing: "0.06em" }}>
            AUDIOMIX
          </span>
          <span className="mini-preset-tag" title={`Active preset: ${preset.name}`}>
            {preset.name}
          </span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 5 }}>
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
            title={pinned ? "Pinned always on top (click to unpin)" : "Pin always on top"}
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
        </div>
      </div>

      {/* Row 2: Quick Action LEDs + Output Switcher */}
      <div className="mini-actions-row">
        <button
          className={`led-btn ${micHwStatus.muted ? "muted" : ""}`}
          onClick={onToggleMicMute}
          title={`Toggle hardware mute on ${micHwStatus.device_name}`}
        >
          {micHwStatus.muted ? <MicOff size={11} /> : <Mic size={11} />}
          {micHwStatus.muted ? "MIC MUTED" : "MIC LIVE"}
        </button>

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
          value={preset.personal_output_device ?? ""}
          onChange={(e) => onOutputDeviceChange(e.target.value || null)}
          title="Switch active output device"
        >
          <option value="">System Default Output</option>
          {outputDevices.map((d) => (
            <option key={d.name} value={d.name}>
              {d.name}
            </option>
          ))}
        </select>
      </div>

      {/* Row 3: Master Volume & ChatMix Sliders */}
      <div className="mini-sliders-row">
        <div className="mini-slider-box">
          <div className="param-label">
            <span style={{ color: "var(--accent-personal)", fontWeight: 700 }}>MASTER</span>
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
            title="Scroll to fine-tune · Double-click for 0.0 dB"
          />
        </div>

        <div className="mini-slider-box">
          <div className="param-label">
            <span style={{ color: "#38bdf8", fontWeight: 700 }}>GAME</span>
            <span>
              {gamePct}/{chatPct}
            </span>
            <span style={{ color: "#a78bfa", fontWeight: 700 }}>CHAT</span>
          </div>
          <input
            type="range"
            min={-1}
            max={1}
            step={0.02}
            value={preset.chatmix}
            onChange={(e) => onChatMix(parseFloat(e.target.value))}
            onWheel={(e) => {
              e.preventDefault();
              const delta = e.deltaY < 0 ? 0.05 : -0.05;
              const next = Math.max(
                -1,
                Math.min(1, Math.round((preset.chatmix + delta) * 100) / 100)
              );
              onChatMix(next);
            }}
            onDoubleClick={() => onChatMix(0)}
            title="ChatMix crossfader · Scroll to nudge · Double-click for 50/50"
          />
        </div>
      </div>
    </div>
  );
};
