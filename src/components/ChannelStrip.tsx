import React from "react";
import {
  Headphones,
  Link2,
  Mic,
  MicOff,
  Radio,
  Unlink,
  Volume2,
  VolumeX,
  Waves,
} from "lucide-react";
import {
  AppAudioSession,
  AudioDeviceInfo,
  BusId,
  CHANNEL_META,
  ChannelState,
  faderToDb,
  formatDb,
  HardwareMicStatus,
  MeterFrame,
  MicTestAction,
  MicTestStatus,
  TestSignalType,
} from "../types/mixer";
import { MeterCanvas } from "./MeterCanvas";
import { AppDropZone, DropTargetId } from "./AppDropZone";

export type DspToggleModule =
  | "denoise"
  | "gate"
  | "eq"
  | "deesser"
  | "spatial"
  | "leveler"
  | "compressor"
  | "limiter";

interface ChannelStripProps {
  channel: ChannelState;
  channelIndex: number;
  channelColor?: { color: string; glow: string };
  streamerMode: boolean;
  horizontalFaders?: boolean;
  showTestGen: boolean;
  selected: boolean;
  assignedSessions: AppAudioSession[];
  isDraggingAny: boolean;
  dropHoverTarget: DropTargetId | null;
  draggingKey: string | null;
  micHwStatus?: HardwareMicStatus;
  micSidetoneGain?: number;
  linkOutputDevices: boolean;
  hideVirtualOutputs?: boolean;
  defaultOutputDevice: string | null;
  outputDevices: AudioDeviceInfo[];
  inputDevices: AudioDeviceInfo[];
  meterRef: React.MutableRefObject<MeterFrame>;
  onSelect: () => void;
  onFaderChange: (bus: BusId, fader: number) => void;
  onMuteToggle: (bus: BusId, muted: boolean) => void;
  onMicHardwareMuteToggle?: (muted: boolean) => void;
  onMicSidetoneGainChange?: (gain: number) => void;
  onMicTestAction?: (action: MicTestAction) => void;
  onToggleDspModule?: (module: DspToggleModule) => void;
  onSoloToggle: (solo: boolean) => void;
  onPanChange: (pan: number) => void;
  onTestSignalChange: (signal: TestSignalType) => void;
  onStartAppDrag: (session: AppAudioSession, e: React.PointerEvent) => void;
  onUnassignApp: (processName: string) => void;
  onOutputDeviceChange: (device: string | null) => void;
  onInputDeviceChange: (device: string | null) => void;
  onToggleLinkOutputs: () => void;
}

export const ChannelStrip: React.FC<ChannelStripProps> = ({
  channel,
  channelIndex,
  channelColor,
  streamerMode,
  horizontalFaders = false,
  showTestGen,
  selected,
  assignedSessions,
  isDraggingAny,
  dropHoverTarget,
  draggingKey,
  micHwStatus,
  micSidetoneGain = 0.75,
  linkOutputDevices,
  hideVirtualOutputs = false,
  defaultOutputDevice,
  outputDevices,
  inputDevices,
  meterRef,
  onSelect,
  onFaderChange,
  onMuteToggle,
  onMicHardwareMuteToggle,
  onMicSidetoneGainChange,
  onMicTestAction,
  onToggleDspModule,
  onSoloToggle,
  onPanChange,
  onTestSignalChange,
  onStartAppDrag,
  onUnassignApp,
  onOutputDeviceChange,
  onInputDeviceChange,
  onToggleLinkOutputs,
}) => {
  const meta = CHANNEL_META[channel.id];
  const accentColor = channelColor?.color ?? meta.color;
  const accentGlow = channelColor?.glow ?? meta.glow;
  const personalDb = faderToDb(channel.personal_fader);
  const streamDb = faderToDb(channel.stream_fader);
  const isMic = channel.id === "mic";
  const [micTestState, setMicTestState] = React.useState<MicTestStatus>("idle");

  React.useEffect(() => {
    if (!isMic) return;
    const id = window.setInterval(() => {
      if (document.hidden) return;
      const next = meterRef.current.mic_test_status ?? "idle";
      setMicTestState((prev) => (prev === next ? prev : next));
    }, 150);
    return () => window.clearInterval(id);
  }, [isMic, meterRef]);

  return (
    <div
      className={`channel-strip ${selected ? "selected" : ""}`}
      style={
        {
          "--ch-color": accentColor,
          "--ch-glow": accentGlow,
        } as React.CSSProperties
      }
      onClick={onSelect}
    >
      <div className="channel-header">
        <div className="channel-badge">
          <div className="channel-accent-bar" />
          <div style={{ minWidth: 0 }}>
            <div className="channel-name">{meta.label}</div>
            <div className="channel-sub">
              {isMic && micHwStatus?.available
                ? micHwStatus.device_name
                : channel.input_device
                  ? channel.input_device
                  : meta.subtitle}
            </div>
          </div>
        </div>

        {/* Compact Test Signal Gen selector in header (hidden unless enabled or active) */}
        {(showTestGen || channel.test_signal !== "off") && (
          <div
            className="header-testgen"
            onClick={(e) => e.stopPropagation()}
            title="Built-in DSP test signal generator"
          >
            <Waves
              size={11}
              color={channel.test_signal !== "off" ? accentColor : "#64748b"}
            />
            <select
              value={channel.test_signal}
              onChange={(e) =>
                onTestSignalChange(e.target.value as TestSignalType)
              }
            >
              <option value="off">Gen: Off</option>
              <option value="sine440">440Hz</option>
              <option value="pink_noise">Pink</option>
              <option value="chord">Chord</option>
            </select>
          </div>
        )}
      </div>

      {/* Per-Channel Audio Device Selector + Playback Link-All Toggle */}
      <div className="channel-device-row" onClick={(e) => e.stopPropagation()}>
        {isMic ? (
          <>
            <span className="device-row-icon" title="Microphone Input Device (independent from playback link)">
              <Mic size={11} color={accentColor} />
            </span>
            <select
              className="channel-device-select"
              value={channel.input_device ?? ""}
              onChange={(e) => onInputDeviceChange(e.target.value || null)}
              title="Select microphone input device (also controls hardware mute target)"
            >
              <option value="">
                {micHwStatus?.available
                  ? `Auto: ${micHwStatus.device_name}`
                  : "Default Microphone"}
              </option>
              {inputDevices.map((d) => (
                <option key={d.name} value={d.name}>
                  {d.is_virtual ? "[V] " : ""}
                  {d.name}
                </option>
              ))}
            </select>
          </>
        ) : (
          <>
            <button
              className={`link-toggle-btn ${linkOutputDevices ? "linked" : ""}`}
              onClick={onToggleLinkOutputs}
              title={
                linkOutputDevices
                  ? "Linked: changing this output device updates Game, Chat, Media & Aux together (click to unlink)"
                  : "Unlinked: each playback channel can use its own output device (click to link all)"
              }
            >
              {linkOutputDevices ? <Link2 size={11} /> : <Unlink size={11} />}
            </button>
            <select
              className="channel-device-select"
              value={channel.output_device ?? defaultOutputDevice ?? ""}
              onChange={(e) => onOutputDeviceChange(e.target.value || null)}
              title={
                linkOutputDevices
                  ? "Linked Output Device (changes all playback channels)"
                  : `${meta.label} Output Device (independent)`
              }
            >
              <option value="">System Default Output</option>
              {outputDevices
                .filter((d) => !hideVirtualOutputs || !d.is_virtual)
                .map((d) => (
                  <option key={d.name} value={d.name}>
                    {d.is_virtual ? "[V] " : ""}
                    {d.name}
                  </option>
                ))}
            </select>
          </>
        )}
      </div>

      {/* Clickable DSP chain micro-indicators (1-click bypass toggles) */}
      <div className="dsp-indicators" onClick={(e) => e.stopPropagation()}>
        {isMic && (
          <button
            type="button"
            className={`dsp-chip clickable ${channel.denoise.enabled ? "on" : ""}`}
            onClick={() => onToggleDspModule?.("denoise")}
            title={`Click to ${channel.denoise.enabled ? "disable" : "enable"} ${(channel.denoise.engine ?? "deep_filter_net") === "deep_filter_net" ? "DeepFilterNet3 Studio AI" : "AI RNNoise"} on ${meta.label}`}
          >
            {(channel.denoise.engine ?? "deep_filter_net") === "deep_filter_net"
              ? "DFNET3"
              : "RNNOISE"}
          </button>
        )}
        <button
          type="button"
          className={`dsp-chip clickable ${channel.gate.enabled ? "on" : ""}`}
          onClick={() => onToggleDspModule?.("gate")}
          title={`Click to ${channel.gate.enabled ? "disable" : "enable"} Noise Gate on ${meta.label}`}
        >
          GATE
        </button>
        <button
          type="button"
          className={`dsp-chip clickable ${channel.eq_enabled ? "on" : ""}`}
          onClick={() => onToggleDspModule?.("eq")}
          title={`Click to ${channel.eq_enabled ? "bypass" : "enable"} 10-Band EQ on ${meta.label}`}
        >
          EQ
        </button>
        {isMic && (
          <button
            type="button"
            className={`dsp-chip clickable ${channel.enhancer?.deesser_enabled ? "on" : ""}`}
            onClick={() => onToggleDspModule?.("deesser")}
            title={`Click to ${channel.enhancer?.deesser_enabled ? "disable" : "enable"} De-Esser on ${meta.label}`}
          >
            DE-ESS
          </button>
        )}
        {!isMic && (channel.enhancer?.bass_boost_db ?? 0) > 0.1 && (
          <span className="dsp-chip on" title="Bass Boost active">BASS</span>
        )}
        {!isMic && Math.abs((channel.enhancer?.stereo_width ?? 1) - 1) > 0.05 && (
          <span className="dsp-chip on" title="Stereo Width active">WIDE</span>
        )}
        {!isMic && (
          <button
            type="button"
            className={`dsp-chip clickable ${channel.spatial?.enabled ? "on" : ""}`}
            onClick={() => onToggleDspModule?.("spatial")}
            title={`Click to ${channel.spatial?.enabled ? "disable" : "enable"} Headphone Spatial Audio on ${meta.label}`}
          >
            SPATIAL
          </button>
        )}
        <button
          type="button"
          className={`dsp-chip clickable ${channel.leveler?.enabled ? "on" : ""}`}
          onClick={() => onToggleDspModule?.("leveler")}
          title={`Click to ${channel.leveler?.enabled ? "disable" : "enable"} Auto-Leveler (AGC) on ${meta.label}`}
        >
          AGC
        </button>
        <button
          type="button"
          className={`dsp-chip clickable ${channel.compressor.enabled ? "on" : ""}`}
          onClick={() => onToggleDspModule?.("compressor")}
          title={`Click to ${channel.compressor.enabled ? "disable" : "enable"} Compressor on ${meta.label}`}
        >
          COMP
        </button>
        <button
          type="button"
          className={`dsp-chip clickable ${channel.limiter.enabled ? "on" : ""}`}
          onClick={() => onToggleDspModule?.("limiter")}
          title={`Click to ${channel.limiter.enabled ? "disable" : "enable"} Brickwall Limiter on ${meta.label}`}
        >
          LIM
        </button>
      </div>

      {/* Faders + 60 FPS Canvas VU Meter (Horizontal on compact windows, Vertical on tall windows) */}
      {horizontalFaders ? (
        <div
          className="strip-fader-area horizontal"
          onClick={(e) => e.stopPropagation()}
        >
          <div className="h-fader-block">
            <div className="h-fader-head">
              <span className="fader-bus-tag personal">
                {streamerMode ? "PERS" : "MIX"}
              </span>
              <span className="h-fader-readout">{formatDb(personalDb)}</span>
            </div>
            <div className="horizontal-fader-wrap">
              <div className="h-fader-track-bg" />
              <div className="h-fader-unity-mark" title="0 dB Unity" />
              <input
                type="range"
                min={0}
                max={1}
                step={0.005}
                value={channel.personal_fader}
                onChange={(e) =>
                  onFaderChange("personal", parseFloat(e.target.value))
                }
                onWheel={(e) => {
                  e.preventDefault();
                  const delta = e.deltaY < 0 ? 0.025 : -0.025;
                  const next = Math.max(
                    0,
                    Math.min(1, Math.round((channel.personal_fader + delta) * 200) / 200)
                  );
                  onFaderChange("personal", next);
                }}
                onDoubleClick={() => onFaderChange("personal", 0.75)}
                className="horizontal-fader"
                title="Scroll to fine-tune · Double-click to reset to 0.0 dB"
              />
            </div>
          </div>

          <div className="h-meter-row">
            <span className="fader-bus-tag">VU</span>
            <MeterCanvas
              meterRef={meterRef}
              selector={(frame) => frame.channels[channelIndex]}
              orientation="horizontal"
              height={16}
              accentColor={accentColor}
            />
          </div>

          {streamerMode && (
            <div className="h-fader-block">
              <div className="h-fader-head">
                <span className="fader-bus-tag stream">STRM</span>
                <span className="h-fader-readout">{formatDb(streamDb)}</span>
              </div>
              <div className="horizontal-fader-wrap">
                <div className="h-fader-track-bg" />
                <div className="h-fader-unity-mark" title="0 dB Unity" />
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.005}
                  value={channel.stream_fader}
                  onChange={(e) =>
                    onFaderChange("stream", parseFloat(e.target.value))
                  }
                  onWheel={(e) => {
                    e.preventDefault();
                    const delta = e.deltaY < 0 ? 0.025 : -0.025;
                    const next = Math.max(
                      0,
                      Math.min(1, Math.round((channel.stream_fader + delta) * 200) / 200)
                    );
                    onFaderChange("stream", next);
                  }}
                  onDoubleClick={() => onFaderChange("stream", 0.75)}
                  className="horizontal-fader stream-fader"
                  title="Scroll to fine-tune · Double-click to reset Stream fader to 0.0 dB"
                />
              </div>
            </div>
          )}
        </div>
      ) : (
        <div className="strip-fader-area">
          <div className="fader-column">
            <span className="fader-bus-tag personal">
              {streamerMode ? "PERS" : "MIX"}
            </span>
            <div className="vertical-fader-wrap">
              <div className="fader-track-bg" />
              <div className="fader-unity-mark" title="0 dB Unity" />
              <input
                type="range"
                min={0}
                max={1}
                step={0.005}
                value={channel.personal_fader}
                onChange={(e) =>
                  onFaderChange("personal", parseFloat(e.target.value))
                }
                onWheel={(e) => {
                  e.preventDefault();
                  const delta = e.deltaY < 0 ? 0.025 : -0.025;
                  const next = Math.max(
                    0,
                    Math.min(1, Math.round((channel.personal_fader + delta) * 200) / 200)
                  );
                  onFaderChange("personal", next);
                }}
                onDoubleClick={() => onFaderChange("personal", 0.75)}
                className="vertical-fader"
                title="Scroll to fine-tune · Double-click to reset to 0.0 dB"
              />
            </div>
            <span className="fader-readout">{formatDb(personalDb)}</span>
          </div>

          <div className="meter-column">
            <span className="fader-bus-tag">VU</span>
            <MeterCanvas
              meterRef={meterRef}
              selector={(frame) => frame.channels[channelIndex]}
              width={24}
              accentColor={accentColor}
            />
            <span className="fader-readout" style={{ opacity: 0.45 }}>
              dBFS
            </span>
          </div>

          {streamerMode && (
            <div className="fader-column">
              <span className="fader-bus-tag stream">STRM</span>
              <div className="vertical-fader-wrap">
                <div className="fader-track-bg" />
                <div className="fader-unity-mark" title="0 dB Unity" />
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.005}
                  value={channel.stream_fader}
                  onChange={(e) =>
                    onFaderChange("stream", parseFloat(e.target.value))
                  }
                  onWheel={(e) => {
                    e.preventDefault();
                    const delta = e.deltaY < 0 ? 0.025 : -0.025;
                    const next = Math.max(
                      0,
                      Math.min(1, Math.round((channel.stream_fader + delta) * 200) / 200)
                    );
                    onFaderChange("stream", next);
                  }}
                  onDoubleClick={() => onFaderChange("stream", 0.75)}
                  className="vertical-fader stream-fader"
                  title="Scroll to fine-tune · Double-click to reset Stream fader to 0.0 dB"
                />
              </div>
              <span className="fader-readout">{formatDb(streamDb)}</span>
            </div>
          )}
        </div>
      )}

      {isMic && !channel.personal_mute && (
        <div className="mic-strip-extras" onClick={(e) => e.stopPropagation()}>
          <div className="sidetone-mini-row">
            <span title="Headphone Sidetone Volume">MON</span>
            <input
              type="range"
              min={0}
              max={1}
              step={0.01}
              value={micSidetoneGain}
              onChange={(e) =>
                onMicSidetoneGainChange?.(parseFloat(e.target.value))
              }
              onDoubleClick={() => onMicSidetoneGainChange?.(0.75)}
              title={`Sidetone level: ${formatDb(faderToDb(micSidetoneGain))} (double-click to reset 0 dB)`}
            />
          </div>
        </div>
      )}

      {/* Pan Slider */}
      <div className="pan-row" onClick={(e) => e.stopPropagation()}>
        <span>L</span>
        <input
          type="range"
          min={-1}
          max={1}
          step={0.02}
          value={channel.pan}
          onChange={(e) => onPanChange(parseFloat(e.target.value))}
          onWheel={(e) => {
            e.preventDefault();
            const delta = e.deltaY < 0 ? 0.05 : -0.05;
            const next = Math.max(
              -1,
              Math.min(1, Math.round((channel.pan + delta) * 100) / 100)
            );
            onPanChange(next);
          }}
          onDoubleClick={() => onPanChange(0)}
          title={`Pan: ${channel.pan === 0 ? "Center" : channel.pan < 0 ? `L ${Math.round(-channel.pan * 100)}%` : `R ${Math.round(channel.pan * 100)}%`} (scroll to nudge · double-click to center)`}
        />
        <span>R</span>
      </div>

      {/* Mute & Solo LEDs */}
      <div
        className={`strip-actions ${isMic ? "three-col" : ""}`}
        onClick={(e) => e.stopPropagation()}
      >
        {isMic ? (
          streamerMode ? (
            <>
              <button
                className={`led-btn ${channel.personal_mute ? "muted" : ""}`}
                onClick={() => onMuteToggle("personal", !channel.personal_mute)}
                title="Mute headphone self-monitoring (does not mute your hardware mic)"
              >
                {channel.personal_mute ? <VolumeX size={10} /> : <Headphones size={10} />}
                MON
              </button>
              <button
                className={`led-btn ${micHwStatus?.muted ? "muted" : ""}`}
                onClick={() => onMicHardwareMuteToggle?.(!micHwStatus?.muted)}
                title={`Toggle Windows hardware mute on ${micHwStatus?.device_name ?? "Microphone"}`}
              >
                {micHwStatus?.muted ? <MicOff size={10} /> : <Mic size={10} />}
                MIC
              </button>
              <button
                className={`led-btn ${
                  micTestState === "recording"
                    ? "muted"
                    : micTestState === "playing"
                      ? "solo"
                      : ""
                }`}
                onClick={() =>
                  onMicTestAction?.(
                    micTestState === "idle" ? "start_record" : "stop"
                  )
                }
                title="Record 5 seconds of your processed Mic DSP chain and loop it in your headphones"
              >
                <Radio size={10} />
                {micTestState === "recording"
                  ? "REC"
                  : micTestState === "playing"
                    ? "STOP"
                    : "TEST"}
              </button>
            </>
          ) : (
            <>
              <button
                className={`led-btn ${micHwStatus?.muted ? "muted" : ""}`}
                onClick={() => onMicHardwareMuteToggle?.(!micHwStatus?.muted)}
                title={`Toggle Windows hardware mute on ${micHwStatus?.device_name ?? "Microphone"}`}
              >
                {micHwStatus?.muted ? <MicOff size={10} /> : <Mic size={10} />}
                {micHwStatus?.muted ? "MUTE" : "MIC"}
              </button>
              <button
                className={`led-btn ${!channel.personal_mute ? "solo" : ""}`}
                onClick={() => onMuteToggle("personal", !channel.personal_mute)}
                title="Toggle mic monitoring in your headphones"
              >
                <Headphones size={10} /> MON
              </button>
              <button
                className={`led-btn ${
                  micTestState === "recording"
                    ? "muted"
                    : micTestState === "playing"
                      ? "solo"
                      : ""
                }`}
                onClick={() =>
                  onMicTestAction?.(
                    micTestState === "idle" ? "start_record" : "stop"
                  )
                }
                title="Record 5 seconds of your processed Mic DSP chain and loop it in your headphones"
              >
                <Radio size={10} />
                {micTestState === "recording"
                  ? "REC"
                  : micTestState === "playing"
                    ? "STOP"
                    : "TEST"}
              </button>
            </>
          )
        ) : (
          <>
            <button
              className={`led-btn ${channel.personal_mute ? "muted" : ""}`}
              onClick={() => onMuteToggle("personal", !channel.personal_mute)}
              title="Mute Personal Mix"
            >
              {channel.personal_mute ? <VolumeX size={11} /> : <Headphones size={11} />}
              {streamerMode ? "P-MUTE" : "MUTE"}
            </button>

            {streamerMode ? (
              <button
                className={`led-btn ${channel.stream_mute ? "muted" : ""}`}
                onClick={() => onMuteToggle("stream", !channel.stream_mute)}
                title="Mute Stream Mix"
              >
                {channel.stream_mute ? <VolumeX size={11} /> : <Radio size={11} />}
                S-MUTE
              </button>
            ) : (
              <button
                className={`led-btn ${channel.solo ? "solo" : ""}`}
                onClick={() => onSoloToggle(!channel.solo)}
                title="Solo Channel"
              >
                <Volume2 size={11} /> SOLO
              </button>
            )}
          </>
        )}
      </div>

      {streamerMode && (
        isMic ? (
          <div className="led-btn strip-action-spacer" aria-hidden="true">
            SOLO
          </div>
        ) : (
          <button
            className={`led-btn ${channel.solo ? "solo" : ""}`}
            onClick={(e) => {
              e.stopPropagation();
              onSoloToggle(!channel.solo);
            }}
            title="Solo Channel"
          >
            SOLO
          </button>
        )
      )}

      {/* Sonar-Style Drag & Drop Apps Box */}
      <AppDropZone
        dropTarget={channel.id}
        title="Apps"
        accentColor={accentColor}
        sessions={assignedSessions}
        isDraggingAny={isDraggingAny}
        isDropHover={dropHoverTarget === channel.id}
        draggingKey={draggingKey}
        acceptDrop={!isMic}
        onStartDrag={onStartAppDrag}
        onUnassign={onUnassignApp}
      />
    </div>
  );
};
