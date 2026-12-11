import React, { useEffect, useRef, useState } from "react";
import { ArrowLeftRight, Power, RotateCcw, Shield, Sliders, Sparkles } from "lucide-react";
import {
  CHANNEL_META,
  ChannelId,
  ChannelState,
  CompressorConfig,
  DenoiseConfig,
  EqBandConfig,
  FilterType,
  GateConfig,
  LimiterConfig,
  MeterFrame,
} from "../types/mixer";
import { EqCanvas } from "./EqCanvas";

interface DspPanelProps {
  channel: ChannelState;
  channelIndex: number;
  sampleRate: number;
  meterRef: React.MutableRefObject<MeterFrame>;
  onInputGainChange: (db: number) => void;
  onDenoiseChange: (cfg: DenoiseConfig) => void;
  onGateChange: (cfg: GateConfig) => void;
  onEqEnabledChange: (enabled: boolean) => void;
  onEqBandChange: (bandIdx: number, cfg: EqBandConfig) => void;
  onApplyEqBands: (bands: EqBandConfig[]) => void;
  onCompressorChange: (cfg: CompressorConfig) => void;
  onLimiterChange: (cfg: LimiterConfig) => void;
}

const FILTER_LABELS: Record<FilterType, string> = {
  high_pass: "HPF",
  low_shelf: "Low Shelf",
  peaking: "Peak",
  high_shelf: "High Shelf",
  low_pass: "LPF",
};

export const DspPanel: React.FC<DspPanelProps> = ({
  channel,
  channelIndex,
  sampleRate,
  meterRef,
  onInputGainChange,
  onDenoiseChange,
  onGateChange,
  onEqEnabledChange,
  onEqBandChange,
  onApplyEqBands,
  onCompressorChange,
  onLimiterChange,
}) => {
  const [selectedBand, setSelectedBand] = useState(2);
  const [grDb, setGrDb] = useState(0);
  const [gateOpen, setGateOpen] = useState(true);
  const [, setAbVersion] = useState(0);

  // Per-channel EQ A/B compare snapshots (first toggle compares current EQ against flat 0 dB)
  const eqAbRef = useRef<
    Partial<
      Record<
        ChannelId,
        { active: "A" | "B"; slotA: EqBandConfig[]; slotB: EqBandConfig[] }
      >
    >
  >({});

  const meta = CHANNEL_META[channel.id];
  const activeBand = channel.eq_bands[selectedBand] ?? channel.eq_bands[0];
  const abSlot: "A" | "B" = eqAbRef.current[channel.id]?.active ?? "A";

  const cloneBands = (bands: EqBandConfig[]): EqBandConfig[] =>
    bands.map((b) => ({ ...b }));

  const flattenBands = (bands: EqBandConfig[]): EqBandConfig[] =>
    bands.map((b) => ({ ...b, gain_db: 0 }));

  const handleToggleAb = () => {
    const existing = eqAbRef.current[channel.id];
    if (!existing) {
      const slotA = cloneBands(channel.eq_bands);
      const slotB = flattenBands(channel.eq_bands);
      eqAbRef.current[channel.id] = { active: "B", slotA, slotB };
      onApplyEqBands(slotB);
    } else if (existing.active === "A") {
      existing.slotA = cloneBands(channel.eq_bands);
      existing.active = "B";
      onApplyEqBands(cloneBands(existing.slotB));
    } else {
      existing.slotB = cloneBands(channel.eq_bands);
      existing.active = "A";
      onApplyEqBands(cloneBands(existing.slotA));
    }
    setAbVersion((v) => v + 1);
  };

  const handleResetEq = () => {
    const flat = flattenBands(channel.eq_bands);
    const existing = eqAbRef.current[channel.id];
    if (existing) {
      if (existing.active === "A") {
        existing.slotA = cloneBands(flat);
      } else {
        existing.slotB = cloneBands(flat);
      }
    }
    onApplyEqBands(flat);
    setAbVersion((v) => v + 1);
  };

  const handleBandEdit = (bandIdx: number, cfg: EqBandConfig) => {
    const existing = eqAbRef.current[channel.id];
    if (existing) {
      const target = existing.active === "A" ? existing.slotA : existing.slotB;
      if (target[bandIdx]) {
        target[bandIdx] = { ...cfg };
      }
    }
    onEqBandChange(bandIdx, cfg);
  };

  // Calm 15 Hz poll for numeric GR & Gate LED (no 60 FPS React overhead)
  useEffect(() => {
    const id = window.setInterval(() => {
      const m = meterRef.current.channels[channelIndex];
      if (m) {
        setGrDb(m.gain_reduction_db);
        setGateOpen(m.gate_open);
      }
    }, 66);
    return () => window.clearInterval(id);
  }, [channelIndex, meterRef]);

  return (
    <div className="dsp-rack">
      {/* Left Column: Input Stage, RNNoise (Mic), Noise Gate */}
      <div className="dsp-module-card">
        <div className="dsp-module-header">
          <span style={{ color: meta.color }}>{meta.label} INPUT &amp; GATE</span>
          <span
            style={{
              fontSize: 9,
              padding: "1px 5px",
              borderRadius: 4,
              background: gateOpen
                ? "rgba(52, 211, 153, 0.16)"
                : "rgba(244, 63, 94, 0.2)",
              color: gateOpen ? "#34d399" : "#fda4af",
            }}
          >
            {gateOpen ? "OPEN" : "GATED"}
          </span>
        </div>

        <div className="param-row">
          <div className="param-label">
            <span>Input Gain</span>
            <span>
              {channel.input_gain_db > 0 ? "+" : ""}
              {channel.input_gain_db.toFixed(1)} dB
            </span>
          </div>
          <input
            type="range"
            min={-24}
            max={24}
            step={0.5}
            value={channel.input_gain_db}
            onChange={(e) => onInputGainChange(parseFloat(e.target.value))}
            onWheel={(e) => {
              e.preventDefault();
              const delta = e.deltaY < 0 ? 0.5 : -0.5;
              const next = Math.max(
                -24,
                Math.min(24, Math.round((channel.input_gain_db + delta) * 2) / 2)
              );
              onInputGainChange(next);
            }}
            onDoubleClick={() => onInputGainChange(0)}
            title="Scroll to fine-tune (±0.5 dB) · Double-click to reset to 0.0 dB"
          />
        </div>

        {channel.id === "mic" && (
          <div
            style={{
              padding: "6px 8px",
              borderRadius: 6,
              background: "rgba(251, 113, 133, 0.07)",
              border: "1px solid rgba(251, 113, 133, 0.22)",
              display: "flex",
              flexDirection: "column",
              gap: 5,
            }}
          >
            <div className="dsp-module-header">
              <span style={{ display: "flex", alignItems: "center", gap: 4, color: "#fda4af" }}>
                <Sparkles size={11} /> AI RNNOISE
              </span>
              <button
                className={`btn small ${channel.denoise.enabled ? "active" : ""}`}
                onClick={() =>
                  onDenoiseChange({
                    ...channel.denoise,
                    enabled: !channel.denoise.enabled,
                  })
                }
              >
                <Power size={10} /> {channel.denoise.enabled ? "ON" : "OFF"}
              </button>
            </div>
            <div className="param-row">
              <div className="param-label">
                <span>Suppression Mix</span>
                <span>{Math.round(channel.denoise.strength * 100)}%</span>
              </div>
              <input
                type="range"
                min={0}
                max={1}
                step={0.05}
                value={channel.denoise.strength}
                onChange={(e) =>
                  onDenoiseChange({
                    ...channel.denoise,
                    strength: parseFloat(e.target.value),
                  })
                }
              />
            </div>
          </div>
        )}

        <div className="dsp-module-header" style={{ marginTop: 2 }}>
          <span>Noise Gate</span>
          <button
            className={`btn small ${channel.gate.enabled ? "active" : ""}`}
            onClick={() =>
              onGateChange({ ...channel.gate, enabled: !channel.gate.enabled })
            }
          >
            <Power size={10} /> {channel.gate.enabled ? "ON" : "OFF"}
          </button>
        </div>

        <div className="param-row">
          <div className="param-label">
            <span>Threshold</span>
            <span>{channel.gate.threshold_db.toFixed(0)} dB</span>
          </div>
          <input
            type="range"
            min={-72}
            max={-6}
            step={1}
            value={channel.gate.threshold_db}
            onChange={(e) =>
              onGateChange({
                ...channel.gate,
                threshold_db: parseFloat(e.target.value),
              })
            }
          />
        </div>

        <div className="param-row">
          <div className="param-label">
            <span>Release</span>
            <span>{channel.gate.release_ms.toFixed(0)} ms</span>
          </div>
          <input
            type="range"
            min={20}
            max={500}
            step={10}
            value={channel.gate.release_ms}
            onChange={(e) =>
              onGateChange({
                ...channel.gate,
                release_ms: parseFloat(e.target.value),
              })
            }
          />
        </div>

        <div className="param-row">
          <div className="param-label">
            <span>Attenuation Range</span>
            <span>{channel.gate.range_db.toFixed(0)} dB</span>
          </div>
          <input
            type="range"
            min={-90}
            max={-6}
            step={2}
            value={channel.gate.range_db}
            onChange={(e) =>
              onGateChange({
                ...channel.gate,
                range_db: parseFloat(e.target.value),
              })
            }
          />
        </div>
      </div>

      {/* Center Column: Interactive 5-Band Parametric EQ */}
      <div className="eq-center-pane">
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 8,
          }}
        >
          <div className="dsp-module-header" style={{ gap: 6 }}>
            <Sliders size={12} color={meta.color} />
            <span>10-BAND PARAMETRIC EQ ({meta.label})</span>
            <button
              className={`btn small ${channel.eq_enabled ? "active" : ""}`}
              onClick={() => onEqEnabledChange(!channel.eq_enabled)}
            >
              <Power size={10} /> {channel.eq_enabled ? "ACTIVE" : "BYPASS"}
            </button>
            <button
              className={`btn small ${abSlot === "B" ? "active" : ""}`}
              onClick={handleToggleAb}
              title={`EQ A/B Compare (currently Slot ${abSlot} — click to toggle between two EQ curves)`}
            >
              <ArrowLeftRight size={10} /> {abSlot === "A" ? "A / B · A" : "A / B · B"}
            </button>
            <button
              className="btn small"
              onClick={handleResetEq}
              title="Flatten all 10 EQ bands to 0.0 dB"
            >
              <RotateCcw size={10} /> Reset
            </button>
          </div>

          {activeBand && (
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                fontSize: 11,
                color: "#94a3b8",
              }}
            >
              <label style={{ display: "flex", alignItems: "center", gap: 4 }}>
                <input
                  type="checkbox"
                  checked={activeBand.enabled}
                  onChange={(e) =>
                    handleBandEdit(selectedBand, {
                      ...activeBand,
                      enabled: e.target.checked,
                    })
                  }
                />
                B{selectedBand + 1}
              </label>
              <span>{FILTER_LABELS[activeBand.filter_type]}</span>
              <span style={{ fontFamily: "Consolas, monospace", color: "var(--text-primary)" }}>
                {activeBand.freq_hz >= 1000
                  ? `${(activeBand.freq_hz / 1000).toFixed(2)} kHz`
                  : `${Math.round(activeBand.freq_hz)} Hz`}
              </span>
              {activeBand.filter_type !== "high_pass" &&
                activeBand.filter_type !== "low_pass" && (
                  <span style={{ fontFamily: "Consolas, monospace", color: meta.color }}>
                    {activeBand.gain_db > 0 ? "+" : ""}
                    {activeBand.gain_db.toFixed(1)} dB
                  </span>
                )}
              <span style={{ fontFamily: "Consolas, monospace" }}>
                Q {activeBand.q.toFixed(2)}
              </span>
            </div>
          )}
        </div>

        <EqCanvas
          bands={channel.eq_bands}
          enabled={channel.eq_enabled}
          sampleRate={sampleRate}
          accentColor={meta.color}
          selectedBand={selectedBand}
          onSelectBand={setSelectedBand}
          onChangeBand={handleBandEdit}
        />

        <div className="eq-band-bar">
          {channel.eq_bands.map((band, idx) => (
            <div
              key={idx}
              className={`eq-band-pill ${idx === selectedBand ? "selected" : ""}`}
              onClick={() => setSelectedBand(idx)}
            >
              <div style={{ display: "flex", justifyContent: "space-between", fontWeight: 700 }}>
                <span>
                  B{idx + 1} {FILTER_LABELS[band.filter_type]}
                </span>
                <span style={{ color: band.enabled ? meta.color : "#475569" }}>
                  {band.enabled ? "●" : "○"}
                </span>
              </div>
              <div style={{ color: "var(--text-secondary)", fontFamily: "Consolas, monospace" }}>
                {band.freq_hz >= 1000
                  ? `${(band.freq_hz / 1000).toFixed(1)}k`
                  : `${Math.round(band.freq_hz)}Hz`}{" "}
                {band.filter_type === "high_pass" || band.filter_type === "low_pass"
                  ? `Q${band.q.toFixed(1)}`
                  : `${band.gain_db > 0 ? "+" : ""}${band.gain_db.toFixed(1)}dB`}
              </div>
            </div>
          ))}
        </div>
      </div>

      {/* Right Column: Dynamics Compressor + Brickwall Limiter */}
      <div className="dsp-module-card">
        <div className="dsp-module-header">
          <span>Compressor</span>
          <button
            className={`btn small ${channel.compressor.enabled ? "active" : ""}`}
            onClick={() =>
              onCompressorChange({
                ...channel.compressor,
                enabled: !channel.compressor.enabled,
              })
            }
          >
            <Power size={10} /> {channel.compressor.enabled ? "ON" : "OFF"}
          </button>
        </div>

        {/* Live Gain Reduction Meter Bar */}
        <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
          <div className="param-label">
            <span>Gain Reduction</span>
            <span style={{ color: grDb < -0.2 ? "#fbbf24" : "#64748b" }}>
              {grDb.toFixed(1)} dB
            </span>
          </div>
          <div
            style={{
              height: 6,
              borderRadius: 3,
              background: "var(--bg-well)",
              overflow: "hidden",
              border: "1px solid var(--border-subtle)",
            }}
          >
            <div
              style={{
                height: "100%",
                width: `${Math.min(100, Math.abs(grDb) * 5)}%`,
                background: "linear-gradient(90deg, #f59e0b, #f43f5e)",
                marginLeft: "auto",
                transition: "width 0.06s linear",
              }}
            />
          </div>
        </div>

        <div className="param-row">
          <div className="param-label">
            <span>Threshold</span>
            <span>{channel.compressor.threshold_db.toFixed(1)} dB</span>
          </div>
          <input
            type="range"
            min={-48}
            max={0}
            step={0.5}
            value={channel.compressor.threshold_db}
            onChange={(e) =>
              onCompressorChange({
                ...channel.compressor,
                threshold_db: parseFloat(e.target.value),
              })
            }
          />
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div className="param-row">
            <div className="param-label">
              <span>Ratio</span>
              <span>{channel.compressor.ratio.toFixed(1)}:1</span>
            </div>
            <input
              type="range"
              min={1}
              max={12}
              step={0.5}
              value={channel.compressor.ratio}
              onChange={(e) =>
                onCompressorChange({
                  ...channel.compressor,
                  ratio: parseFloat(e.target.value),
                })
              }
            />
          </div>
          <div className="param-row">
            <div className="param-label">
              <span>Makeup</span>
              <span>+{channel.compressor.makeup_db.toFixed(1)} dB</span>
            </div>
            <input
              type="range"
              min={0}
              max={18}
              step={0.5}
              value={channel.compressor.makeup_db}
              onChange={(e) =>
                onCompressorChange({
                  ...channel.compressor,
                  makeup_db: parseFloat(e.target.value),
                })
              }
            />
          </div>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div className="param-row">
            <div className="param-label">
              <span>Attack</span>
              <span>{channel.compressor.attack_ms.toFixed(0)} ms</span>
            </div>
            <input
              type="range"
              min={1}
              max={60}
              step={1}
              value={channel.compressor.attack_ms}
              onChange={(e) =>
                onCompressorChange({
                  ...channel.compressor,
                  attack_ms: parseFloat(e.target.value),
                })
              }
            />
          </div>
          <div className="param-row">
            <div className="param-label">
              <span>Release</span>
              <span>{channel.compressor.release_ms.toFixed(0)} ms</span>
            </div>
            <input
              type="range"
              min={20}
              max={500}
              step={10}
              value={channel.compressor.release_ms}
              onChange={(e) =>
                onCompressorChange({
                  ...channel.compressor,
                  release_ms: parseFloat(e.target.value),
                })
              }
            />
          </div>
        </div>

        <div
          className="dsp-module-header"
          style={{
            marginTop: 3,
            paddingTop: 6,
            borderTop: "1px solid rgba(148,163,184,0.14)",
          }}
        >
          <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
            <Shield size={11} /> Brickwall Limiter
          </span>
          <button
            className={`btn small ${channel.limiter.enabled ? "active" : ""}`}
            onClick={() =>
              onLimiterChange({
                ...channel.limiter,
                enabled: !channel.limiter.enabled,
              })
            }
          >
            <Power size={10} /> {channel.limiter.enabled ? "ON" : "OFF"}
          </button>
        </div>

        <div className="param-row">
          <div className="param-label">
            <span>Output Ceiling</span>
            <span>{channel.limiter.ceiling_db.toFixed(1)} dBFS</span>
          </div>
          <input
            type="range"
            min={-12}
            max={0}
            step={0.1}
            value={channel.limiter.ceiling_db}
            onChange={(e) =>
              onLimiterChange({
                ...channel.limiter,
                ceiling_db: parseFloat(e.target.value),
              })
            }
          />
        </div>
      </div>
    </div>
  );
};
