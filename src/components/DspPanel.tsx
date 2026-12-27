import React, { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  Activity,
  ArrowLeftRight,
  CheckCircle2,
  ChevronDown,
  Headphones,
  Mic,
  Play,
  Power,
  Radio,
  RotateCcw,
  Search,
  Shield,
  Sliders,
  Sparkles,
  Square,
  AlertTriangle,
  Compass,
  Gauge,
} from "lucide-react";
import {
  AutoLevelerConfig,
  CHANNEL_META,
  ChannelEnhancerConfig,
  ChannelId,
  ChannelState,
  CompressorConfig,
  DenoiseConfig,
  EqBandConfig,
  faderToDb,
  FilterType,
  formatDb,
  formatLufs,
  GateConfig,
  LimiterConfig,
  MeterFrame,
  MicTestAction,
  MicTestStatus,
  SpatialConfig,
  SpatialMode,
} from "../types/mixer";
import {
  EQ_PRESET_CATEGORIES,
  EqPresetDefinition,
  orderedCategoriesForChannel,
  PRO_EQ_PRESETS,
} from "../data/eqPresets";
import { EqCanvas } from "./EqCanvas";

interface MicCheckResult {
  status: "optimal" | "quiet" | "hot" | "noisy" | "silent";
  headline: string;
  detail: string;
  gainFixDb?: number;
  suggestDenoise?: boolean;
}

interface DspPanelProps {
  channel: ChannelState;
  channelIndex: number;
  channelColor?: { color: string; glow: string };
  streamerMode: boolean;
  nativeVirtualSpeakers: boolean;
  sampleRate: number;
  micSidetoneGain: number;
  meterRef: React.MutableRefObject<MeterFrame>;
  spectrumRef: React.MutableRefObject<number[]>;
  onOpenRouter: () => void;
  onInputGainChange: (db: number) => void;
  onDenoiseChange: (cfg: DenoiseConfig) => void;
  onGateChange: (cfg: GateConfig) => void;
  onEqEnabledChange: (enabled: boolean) => void;
  onEqBandChange: (bandIdx: number, cfg: EqBandConfig) => void;
  onApplyEqBands: (bands: EqBandConfig[]) => void;
  onToggleEqAb: () => void;
  onEnhancerChange: (cfg: ChannelEnhancerConfig) => void;
  onSpatialChange: (cfg: SpatialConfig) => void;
  onLevelerChange: (cfg: AutoLevelerConfig) => void;
  onCompressorChange: (cfg: CompressorConfig) => void;
  onLimiterChange: (cfg: LimiterConfig) => void;
  onMicSidetoneGainChange: (gain: number) => void;
  onMicTestAction: (action: MicTestAction) => void;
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
  channelColor,
  streamerMode,
  nativeVirtualSpeakers,
  sampleRate,
  micSidetoneGain,
  meterRef,
  spectrumRef,
  onOpenRouter,
  onInputGainChange,
  onDenoiseChange,
  onGateChange,
  onEqEnabledChange,
  onEqBandChange,
  onApplyEqBands,
  onToggleEqAb,
  onEnhancerChange,
  onSpatialChange,
  onLevelerChange,
  onCompressorChange,
  onLimiterChange,
  onMicSidetoneGainChange,
  onMicTestAction,
}) => {
  const [selectedBand, setSelectedBand] = useState(2);
  const [rightTab, setRightTab] = useState<"dynamics" | "space">("dynamics");
  const [micLeftTab, setMicLeftTab] = useState<"gate" | "tools">("gate");
  const [grDb, setGrDb] = useState(0);
  const [levelerGainDb, setLevelerGainDb] = useState(0);
  const [gateOpen, setGateOpen] = useState(true);
  const [micLufs, setMicLufs] = useState(-96);
  const [micTestStatus, setMicTestStatus] = useState<MicTestStatus>("idle");
  const [micTestProgress, setMicTestProgress] = useState(0);
  const [showSpectrum, setShowSpectrum] = useState(true);
  const [presetMenuOpen, setPresetMenuOpen] = useState(false);
  const [presetMenuPos, setPresetMenuPos] = useState<{ left: number; bottom: number } | null>(null);
  const [presetSearch, setPresetSearch] = useState("");
  const presetWrapRef = useRef<HTMLDivElement | null>(null);
  const presetPortalRef = useRef<HTMLDivElement | null>(null);
  const [micCheckProgress, setMicCheckProgress] = useState<number | null>(null);
  const [micCheckLivePeak, setMicCheckLivePeak] = useState<number>(-96);
  const [micCheckResult, setMicCheckResult] = useState<MicCheckResult | null>(null);
  const micCheckRafRef = useRef<number | null>(null);
  const loopbackRecSamplesRef = useRef<{ peaks: number[]; clipped: boolean; lufs: number } | null>(null);
  const prevMicTestStatusRef = useRef<MicTestStatus>("idle");
  const denoiseEnabledRef = useRef(channel.denoise.enabled);
  denoiseEnabledRef.current = channel.denoise.enabled;

  // Cancel any in-flight 5s Mic Check if the user switches away from the Mic channel
  useEffect(() => {
    if (channel.id !== "mic" && micCheckRafRef.current !== null) {
      window.cancelAnimationFrame(micCheckRafRef.current);
      micCheckRafRef.current = null;
      setMicCheckProgress(null);
    }
  }, [channel.id]);

  const meta = CHANNEL_META[channel.id];
  const accentColor = channelColor?.color ?? meta.color;
  const isLiveDsp =
    channel.test_signal !== "off" ||
    (channel.id === "mic"
      ? true
      : nativeVirtualSpeakers || channel.input_device !== null);
  const enhancer: ChannelEnhancerConfig = channel.enhancer ?? {
    deesser_enabled: false,
    deesser_amount: 0.45,
    bass_boost_db: 0,
    stereo_width: 1.0,
  };
  const leveler: AutoLevelerConfig = channel.leveler ?? {
    enabled: false,
    target_db: -18,
    max_boost_db: 12,
  };
  const spatial: SpatialConfig = channel.spatial ?? {
    enabled: false,
    mode: "fps_wide_stage",
    immersion: 0.55,
    distance: 0.35,
  };
  const activeBand = channel.eq_bands[selectedBand] ?? channel.eq_bands[0];
  const abSlot: "A" | "B" = (channel.eq_ab_slot ?? "a") === "b" ? "B" : "A";

  const filteredEqPresetGroups = useMemo(() => {
    const q = presetSearch.trim().toLowerCase();
    const order = orderedCategoriesForChannel(channel.id);
    return order
      .map((catId) => {
        const metaCat = EQ_PRESET_CATEGORIES.find((c) => c.id === catId)!;
        const items = PRO_EQ_PRESETS.filter(
          (p) =>
            p.category === catId &&
            (!q ||
              p.name.toLowerCase().includes(q) ||
              p.description.toLowerCase().includes(q) ||
              metaCat.label.toLowerCase().includes(q))
        );
        return { ...metaCat, items };
      })
      .filter((g) => g.items.length > 0);
  }, [channel.id, presetSearch]);

  useEffect(() => {
    if (!presetMenuOpen) return;
    const updatePos = () => {
      const rect = presetWrapRef.current?.getBoundingClientRect();
      if (!rect) return;
      const popW = 320;
      const left = Math.max(10, Math.min(rect.left, window.innerWidth - popW - 10));
      const bottom = Math.max(10, window.innerHeight - rect.top + 6);
      setPresetMenuPos({ left, bottom });
    };
    updatePos();
    const onDocDown = (e: MouseEvent) => {
      const target = e.target as Node;
      const inTrigger = presetWrapRef.current?.contains(target) ?? false;
      const inPortal = presetPortalRef.current?.contains(target) ?? false;
      if (!inTrigger && !inPortal) {
        setPresetMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPresetMenuOpen(false);
    };
    window.addEventListener("resize", updatePos);
    document.addEventListener("mousedown", onDocDown);
    document.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("resize", updatePos);
      document.removeEventListener("mousedown", onDocDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [presetMenuOpen]);

  const handleApplyEqPreset = (presetDef: EqPresetDefinition) => {
    const cloned = presetDef.bands.map((b) => ({ ...b }));
    if (channel.id === "mic" && presetDef.id === "flat_reference") {
      cloned[0] = { ...cloned[0], enabled: true, freq_hz: 80 };
    }
    if (!channel.eq_enabled) {
      onEqEnabledChange(true);
    }
    onApplyEqBands(cloned);
    setPresetMenuOpen(false);
    setPresetSearch("");
  };

  const renderEqSparkline = (bands: EqBandConfig[]) => {
    const pts = bands.map((b, i) => {
      const x = 3 + (i / (bands.length - 1)) * 46;
      const g =
        b.filter_type === "high_pass"
          ? b.enabled
            ? -4
            : 0
          : b.enabled
            ? b.gain_db
            : 0;
      const y = 11 - Math.max(-7, Math.min(7, g)) * 1.25;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    });
    return (
      <svg className="eq-preset-spark" viewBox="0 0 52 22" aria-hidden="true">
        <line
          x1="2"
          y1="11"
          x2="50"
          y2="11"
          stroke="currentColor"
          strokeOpacity="0.18"
          strokeWidth="1"
        />
        <polyline
          fill="none"
          stroke={accentColor}
          strokeWidth="1.6"
          strokeLinecap="round"
          strokeLinejoin="round"
          points={pts.join(" ")}
        />
      </svg>
    );
  };

  const flattenBands = (bands: EqBandConfig[]): EqBandConfig[] =>
    bands.map((b) => ({ ...b, gain_db: 0 }));

  const handleToggleAb = () => {
    onToggleEqAb();
  };

  const handleResetEq = () => {
    const flat = flattenBands(channel.eq_bands);
    onApplyEqBands(flat);
  };

  const handleBandEdit = (bandIdx: number, cfg: EqBandConfig) => {
    onEqBandChange(bandIdx, cfg);
  };

  const evaluateMicCheck = (
    peaks: number[],
    clipped: boolean,
    endLufs: number
  ): MicCheckResult => {
    const valid = peaks.filter((p) => Number.isFinite(p));
    const sorted = [...valid].sort((a, b) => a - b);
    const rawMax = sorted.length ? sorted[sorted.length - 1] : -96;
    const lufsFallback = Number.isFinite(endLufs) && endLufs > -60 ? endLufs : -96;
    const maxPeak = Math.max(rawMax, lufsFallback);
    const floorPeak = sorted.length
      ? sorted[Math.floor(sorted.length * 0.15)]
      : -96;
    const activeSpeech = sorted.filter((p) => p > -44);
    const avgSpeech = activeSpeech.length
      ? activeSpeech.reduce((a, b) => a + b, 0) / activeSpeech.length
      : lufsFallback;

    if (maxPeak <= -55) {
      return {
        status: "silent",
        headline: "No Signal",
        detail: "Check mic mute or input device and speak normally.",
      };
    } else if (clipped || maxPeak >= -2.5) {
      const drop = Math.max(-12, Math.min(-3, Math.round((-10 - maxPeak) * 2) / 2));
      return {
        status: "hot",
        headline: clipped ? "Clipping Detected" : "Too Hot",
        detail: `Peak ${maxPeak.toFixed(1)} dBFS (${formatLufs(endLufs)}). Lower gain to avoid distortion.`,
        gainFixDb: drop,
      };
    } else if (maxPeak < -20 || avgSpeech < -28) {
      const boost = Math.max(3, Math.min(12, Math.round((-12 - maxPeak) * 2) / 2));
      return {
        status: "quiet",
        headline: "Too Quiet",
        detail: `Peak ${maxPeak.toFixed(1)} dBFS (${formatLufs(endLufs)}). Boost Input Gain by +${boost.toFixed(1)} dB.`,
        gainFixDb: boost,
      };
    } else if (floorPeak > -40 && !denoiseEnabledRef.current) {
      return {
        status: "noisy",
        headline: "Noisy Background",
        detail: `Room floor ${floorPeak.toFixed(0)} dBFS · Speech peak ${maxPeak.toFixed(1)} dBFS.`,
        suggestDenoise: true,
      };
    } else {
      return {
        status: "optimal",
        headline: "Optimal Voice Level",
        detail: `Peak ${maxPeak.toFixed(1)} dBFS · ${formatLufs(endLufs)} · Floor ${floorPeak.toFixed(0)} dBFS.`,
      };
    }
  };

  // Calm 10 Hz poll for numeric GR, Gate LED, and Mic LUFS (paused when hidden in tray)
  useEffect(() => {
    const id = window.setInterval(() => {
      if (document.hidden) return;
      const f = meterRef.current;
      const m = f.channels[channelIndex];
      if (m) {
        const nextGr = Math.round(m.gain_reduction_db * 10) / 10;
        const nextAgc = Math.round((m.leveler_gain_db ?? 0) * 10) / 10;
        setGrDb((prev) => (prev === nextGr ? prev : nextGr));
        setLevelerGainDb((prev) => (prev === nextAgc ? prev : nextAgc));
        setGateOpen((prev) => (prev === m.gate_open ? prev : m.gate_open));
      }
      if (channel.id === "mic") {
        const nextLufs = Math.round(f.mic_lufs * 10) / 10;
        setMicLufs((prev) => (prev === nextLufs ? prev : nextLufs));
        const nextSt = f.mic_test_status ?? "idle";
        const nextProg = Math.round((f.mic_test_progress ?? 0) * 100);
        setMicTestStatus((prev) => (prev === nextSt ? prev : nextSt));
        setMicTestProgress((prev) => (prev === nextProg ? prev : nextProg));

        const micM = f.channels[4];
        const livePeak = micM
          ? Math.max(micM.peak_l_db, micM.peak_r_db, micM.rms_l_db, micM.rms_r_db)
          : -96;

        // Auto-clear a stale "No Signal" banner the instant live speech is detected
        if (livePeak > -45 || (Number.isFinite(f.mic_lufs) && f.mic_lufs > -45)) {
          setMicCheckResult((prev) => (prev?.status === "silent" ? null : prev));
        }

        // Automatically capture & grade Mic levels during a 5s Test Mic Loopback recording
        if (nextSt === "recording") {
          if (!loopbackRecSamplesRef.current) {
            loopbackRecSamplesRef.current = { peaks: [], clipped: false, lufs: -96 };
          }
          const rec = loopbackRecSamplesRef.current;
          rec.peaks.push(livePeak);
          if (micM?.clipping || livePeak >= -0.5) rec.clipped = true;
          if (Number.isFinite(f.mic_lufs) && f.mic_lufs > rec.lufs) {
            rec.lufs = f.mic_lufs;
          }
        } else if (
          prevMicTestStatusRef.current === "recording" &&
          nextSt === "playing" &&
          loopbackRecSamplesRef.current
        ) {
          const rec = loopbackRecSamplesRef.current;
          loopbackRecSamplesRef.current = null;
          if (rec.peaks.length >= 5) {
            const finalLufs = Number.isFinite(f.mic_lufs) && f.mic_lufs > rec.lufs ? f.mic_lufs : rec.lufs;
            setMicCheckResult(evaluateMicCheck(rec.peaks, rec.clipped, finalLufs));
          }
        } else if (nextSt === "idle") {
          loopbackRecSamplesRef.current = null;
        }
        prevMicTestStatusRef.current = nextSt;
      }
    }, 100);
    return () => window.clearInterval(id);
  }, [channelIndex, channel.id, meterRef]);

  useEffect(() => {
    return () => {
      if (micCheckRafRef.current !== null) {
        window.cancelAnimationFrame(micCheckRafRef.current);
      }
    };
  }, []);

  const startMicCheck = () => {
    if (micCheckRafRef.current !== null) {
      window.cancelAnimationFrame(micCheckRafRef.current);
      micCheckRafRef.current = null;
    }
    setMicCheckResult(null);
    setMicCheckProgress(0);
    setMicCheckLivePeak(-96);

    const peaks: number[] = [];
    let clipped = false;
    let peakSoFar = -96;
    let bestLufs = -96;
    const durationMs = 5000;
    const startedAt = performance.now();
    let lastUiUpdate = 0;

    const sampleFrame = (now: number) => {
      const f = meterRef.current;
      const m = f.channels[4];
      if (m) {
        const p = Math.max(m.peak_l_db, m.peak_r_db, m.rms_l_db, m.rms_r_db);
        if (Number.isFinite(p)) {
          peaks.push(p);
          if (p > peakSoFar) peakSoFar = p;
        }
        if (m.clipping || p >= -0.5) clipped = true;
      }
      if (Number.isFinite(f.mic_lufs) && f.mic_lufs > bestLufs) {
        bestLufs = f.mic_lufs;
      }

      const elapsed = now - startedAt;
      if (elapsed >= durationMs) {
        micCheckRafRef.current = null;
        setMicCheckProgress(null);
        const endLufs = Number.isFinite(f.mic_lufs) && f.mic_lufs > bestLufs ? f.mic_lufs : bestLufs;
        setMicCheckResult(evaluateMicCheck(peaks, clipped, endLufs));
        return;
      }

      if (now - lastUiUpdate >= 60) {
        lastUiUpdate = now;
        setMicCheckProgress(Math.min(100, Math.round((elapsed / durationMs) * 100)));
        setMicCheckLivePeak(peakSoFar);
      }
      micCheckRafRef.current = window.requestAnimationFrame(sampleFrame);
    };

    micCheckRafRef.current = window.requestAnimationFrame(sampleFrame);
  };

  return (
    <div className="dsp-rack">
      {/* Left Column: Input Stage, RNNoise (Mic), Noise Gate / Mic Tools */}
      <div className="dsp-module-card">
        <div className="dsp-module-header">
          <span style={{ color: accentColor }}>{meta.label} INPUT &amp; GATE</span>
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

        {channel.id === "mic" && (
          <div className="dsp-card-tabs">
            <button
              type="button"
              className={`dsp-card-tab ${micLeftTab === "gate" ? "active" : ""}`}
              onClick={() => setMicLeftTab("gate")}
            >
              Gate &amp; AI
              {(channel.denoise.enabled || channel.gate.enabled) && (
                <span className="dsp-tab-dot" />
              )}
            </button>
            <button
              type="button"
              className={`dsp-card-tab ${micLeftTab === "tools" ? "active" : ""}`}
              onClick={() => setMicLeftTab("tools")}
            >
              Mic Tools
              {(micTestStatus !== "idle" || micCheckProgress !== null) && (
                <span className="dsp-tab-dot live" />
              )}
            </button>
          </div>
        )}

        {(channel.id !== "mic" || micLeftTab === "gate") && (
          <>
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

            {channel.id === "mic" && (() => {
              const denoiseEngine = channel.denoise.engine ?? "deep_filter_net";
              const isDf = denoiseEngine === "deep_filter_net";
              const pct = Math.round(channel.denoise.strength * 100);
              return (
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
                      <Sparkles size={11} /> AI DENOISE
                    </span>
                    <button
                      className={`btn small ${channel.denoise.enabled ? "active" : ""}`}
                      onClick={() =>
                        onDenoiseChange({
                          ...channel.denoise,
                          engine: denoiseEngine,
                          enabled: !channel.denoise.enabled,
                        })
                      }
                    >
                      <Power size={10} /> {channel.denoise.enabled ? "ON" : "OFF"}
                    </button>
                  </div>
                  <div className={`dsp-controls-group ${channel.denoise.enabled ? "" : "bypassed"}`}>
                    <div className="dsp-card-tabs" style={{ marginBottom: 4 }}>
                      <button
                        type="button"
                        className={`dsp-card-tab ${isDf ? "active" : ""}`}
                        onClick={() =>
                          onDenoiseChange({
                            ...channel.denoise,
                            engine: "deep_filter_net",
                          })
                        }
                        title="DeepFilterNet3 Studio AI — stronger background video, music & room noise suppression (~35 ms, pure-Rust CPU)"
                      >
                        DFNet3 (Studio)
                      </button>
                      <button
                        type="button"
                        className={`dsp-card-tab ${!isDf ? "active" : ""}`}
                        onClick={() =>
                          onDenoiseChange({
                            ...channel.denoise,
                            engine: "rnnoise",
                          })
                        }
                        title="RNNoise — ultra-low latency (10 ms) & lowest CPU for fans and keyboards"
                      >
                        RNNoise (Fast)
                      </button>
                    </div>
                    <div className="param-row">
                      <div className="param-label">
                        <span>{isDf ? "Suppression" : "Suppression Mix"}</span>
                        <span>{isDf && pct >= 95 ? "MAX" : `${pct}%`}</span>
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
                            engine: denoiseEngine,
                            strength: parseFloat(e.target.value),
                          })
                        }
                      />
                    </div>
                  </div>
                </div>
              );
            })()}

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

            <div className={`dsp-controls-group ${channel.gate.enabled ? "" : "bypassed"}`}>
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
          </>
        )}

        {channel.id === "mic" && micLeftTab === "tools" && (
          <div
            style={{
              padding: "7px 8px",
              borderRadius: 6,
              background: "var(--bg-well)",
              border: "1px solid var(--border-subtle)",
              display: "flex",
              flexDirection: "column",
              gap: 6,
            }}
          >
            <div className="dsp-module-header">
              <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
                <Mic size={11} color="#fb7185" /> MIC TEST &amp; CALIBRATION
              </span>
              <span
                style={{
                  fontFamily: "Consolas, monospace",
                  fontSize: 10,
                  color:
                    micLufs <= -69.5
                      ? "var(--text-muted)"
                      : micLufs > -10
                        ? "#f43f5e"
                        : micLufs >= -22
                          ? "#34d399"
                          : "#fbbf24",
                }}
                title="Short-Term Mic Loudness (ITU-R BS.1770-4, 3s window; target -18 to -14 LUFS)"
              >
                {formatLufs(micLufs)}
              </span>
            </div>

            {micCheckProgress !== null ? (
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <div className="param-label">
                  <span>
                    {micCheckLivePeak > -55
                      ? `Peak ${micCheckLivePeak.toFixed(1)} dBFS`
                      : "Speak normally..."}
                  </span>
                  <span>{((100 - micCheckProgress) * 0.05).toFixed(1)}s</span>
                </div>
                <div
                  style={{
                    height: 5,
                    borderRadius: 3,
                    background: "var(--bg-input)",
                    overflow: "hidden",
                  }}
                >
                  <div
                    style={{
                      height: "100%",
                      width: `${micCheckProgress}%`,
                      background: "var(--accent-personal)",
                      transition: "width 0.06s linear",
                    }}
                  />
                </div>
              </div>
            ) : (
              <>
                <button
                  className="btn small"
                  style={{ justifyContent: "center" }}
                  onClick={startMicCheck}
                  title="Run a 5-second live speech calibration test to verify mic gain and noise floor"
                >
                  <Activity size={10} /> {micCheckResult ? "Re-Run Mic Check (5s)" : "Run Mic Check (5s)"}
                </button>
                {/* Live 5-second Processed Mic Loopback Recorder */}
                {micTestStatus === "idle" ? (
                  <button
                    className="btn small"
                    style={{ justifyContent: "center" }}
                    onClick={() => onMicTestAction("start_record")}
                    title="Record 5 seconds of your fully processed Mic chain (RNNoise + Gate + EQ + De-Esser + Comp) and loop it in your headphones"
                  >
                    <Radio size={10} color="#fb7185" /> Test Mic Loopback (5s)
                  </button>
                ) : (
                  <div className="mic-test-box">
                    <div className="param-label">
                      <span style={{ color: micTestStatus === "recording" ? "#fb7185" : "#34d399", fontWeight: 700 }}>
                        {micTestStatus === "recording"
                          ? `● Recording ${(micTestProgress * 0.05).toFixed(1)}s / 5.0s`
                          : "▶ Playing Processed Mic Loop"}
                      </span>
                      <div style={{ display: "flex", gap: 4 }}>
                        {micTestStatus === "recording" && micTestProgress >= 12 && (
                          <button
                            className="btn small active"
                            style={{ padding: "1px 6px", fontSize: 9 }}
                            onClick={() => onMicTestAction("play_loop")}
                            title="Play recorded clip now"
                          >
                            <Play size={8} /> Play
                          </button>
                        )}
                        <button
                          className="btn small"
                          style={{ padding: "1px 6px", fontSize: 9 }}
                          onClick={() => onMicTestAction("stop")}
                          title="Stop mic loopback test"
                        >
                          <Square size={8} /> Stop
                        </button>
                      </div>
                    </div>
                    <div className="mic-test-bar-bg">
                      <div
                        className="mic-test-bar-fill"
                        style={{
                          width: `${micTestProgress}%`,
                          background: micTestStatus === "recording" ? "#fb7185" : "#34d399",
                        }}
                      />
                    </div>
                  </div>
                )}

                {/* Dedicated Headphone Sidetone (MON) Volume Slider */}
                <div className="param-row" style={{ marginTop: 2 }}>
                  <div className="param-label">
                    <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                      <Headphones size={10} color={accentColor} /> Sidetone (MON) Level
                    </span>
                    <span>{formatDb(faderToDb(micSidetoneGain))}</span>
                  </div>
                  <input
                    type="range"
                    min={0}
                    max={1}
                    step={0.01}
                    value={micSidetoneGain}
                    onChange={(e) => onMicSidetoneGainChange(parseFloat(e.target.value))}
                    onDoubleClick={() => onMicSidetoneGainChange(0.75)}
                    title="Dedicated headphone monitoring volume when MON is enabled (independent of Discord/OBS mic level · double-click to reset 0 dB)"
                  />
                </div>
                {micCheckResult && (
                  <div
                    style={{
                      fontSize: 10,
                      lineHeight: 1.35,
                      padding: "4px 6px",
                      borderRadius: 5,
                      background:
                        micCheckResult.status === "optimal"
                          ? "rgba(52, 211, 153, 0.14)"
                          : micCheckResult.status === "hot"
                            ? "rgba(244, 63, 94, 0.16)"
                            : micCheckResult.status === "silent"
                              ? "rgba(148, 163, 184, 0.12)"
                              : "rgba(251, 191, 36, 0.15)",
                      color:
                        micCheckResult.status === "optimal"
                          ? "#34d399"
                          : micCheckResult.status === "hot"
                            ? "#fda4af"
                            : micCheckResult.status === "silent"
                              ? "var(--text-secondary)"
                              : "#fbbf24",
                      display: "flex",
                      flexDirection: "column",
                      gap: 4,
                    }}
                  >
                    <div style={{ fontWeight: 700, display: "flex", alignItems: "center", gap: 4 }}>
                      {micCheckResult.status === "optimal" ? (
                        <CheckCircle2 size={11} />
                      ) : (
                        <AlertTriangle size={11} />
                      )}
                      {micCheckResult.headline}
                    </div>
                    <div style={{ color: "var(--text-primary)", opacity: 0.9 }}>
                      {micCheckResult.detail}
                    </div>
                    {micCheckResult.gainFixDb !== undefined && (
                      <button
                        className="btn small active"
                        style={{ justifyContent: "center" }}
                        onClick={() => {
                          const next = Math.max(
                            -24,
                            Math.min(
                              24,
                              Math.round(
                                (channel.input_gain_db + micCheckResult.gainFixDb!) * 2
                              ) / 2
                            )
                          );
                          onInputGainChange(next);
                          setMicCheckResult(null);
                        }}
                      >
                        Auto-Fix Input Gain ({micCheckResult.gainFixDb > 0 ? "+" : ""}
                        {micCheckResult.gainFixDb.toFixed(1)} dB)
                      </button>
                    )}
                    {micCheckResult.suggestDenoise && (
                      <button
                        className="btn small active"
                        style={{ justifyContent: "center" }}
                        onClick={() => {
                          onDenoiseChange({
                            ...channel.denoise,
                            enabled: true,
                            engine: channel.denoise.engine ?? "deep_filter_net",
                          });
                          setMicCheckResult(null);
                        }}
                      >
                        Enable AI Denoise (DFNet3)
                      </button>
                    )}
                  </div>
                )}
              </>
            )}
          </div>
        )}
      </div>

      {/* Center Column: Interactive 10-Band Parametric EQ */}
      <div className="eq-center-pane">
        <div className="eq-header-bar">
          <div className="dsp-module-header eq-header-controls">
            <Sliders size={12} color={accentColor} style={{ flexShrink: 0 }} />
            <span className="eq-title-text">10-BAND EQ ({meta.label})</span>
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
            <div className="eq-preset-wrap" ref={presetWrapRef}>
              <button
                type="button"
                className={`btn small ${presetMenuOpen ? "active" : ""}`}
                onClick={() => setPresetMenuOpen((v) => !v)}
                title={`Load a curated Pro EQ curve onto ${meta.label} without changing other channels`}
              >
                <Sparkles size={10} /> Presets <ChevronDown size={10} />
              </button>
              {presetMenuOpen &&
                presetMenuPos &&
                createPortal(
                  <div
                    ref={presetPortalRef}
                    className="eq-preset-popover"
                    style={{
                      left: presetMenuPos.left,
                      bottom: presetMenuPos.bottom,
                    }}
                  >
                    <div className="eq-preset-search-row">
                      <Search size={11} color="var(--text-muted)" />
                      <input
                        type="text"
                        value={presetSearch}
                        onChange={(e) => setPresetSearch(e.target.value)}
                        placeholder={`Search EQ presets for ${meta.label}…`}
                        autoFocus
                      />
                    </div>
                    <div className="eq-preset-list">
                      {filteredEqPresetGroups.length === 0 ? (
                        <div className="eq-preset-empty">No matching EQ presets</div>
                      ) : (
                        filteredEqPresetGroups.map((group) => (
                          <div key={group.id} className="eq-preset-group">
                            <div className="eq-preset-group-label">{group.label}</div>
                            {group.items.map((item) => (
                              <button
                                key={item.id}
                                type="button"
                                className="eq-preset-item"
                                onClick={() => handleApplyEqPreset(item)}
                              >
                                <div className="eq-preset-item-text">
                                  <span className="eq-preset-item-name">{item.name}</span>
                                  <span className="eq-preset-item-desc">{item.description}</span>
                                </div>
                                {renderEqSparkline(item.bands)}
                              </button>
                            ))}
                          </div>
                        ))
                      )}
                    </div>
                  </div>,
                  document.body
                )}
            </div>
            <button
              className="btn small"
              onClick={handleResetEq}
              title="Flatten all 10 EQ bands to 0.0 dB"
            >
              <RotateCcw size={10} /> Reset
            </button>
            <button
              className={`btn small ${showSpectrum ? "active" : ""}`}
              onClick={() => setShowSpectrum((v) => !v)}
              title="Toggle live real-time FFT spectrum analyzer overlay behind the 10-band EQ"
            >
              <Activity size={10} /> RTA
            </button>
            <button
              className="btn small"
              onClick={onOpenRouter}
              style={
                isLiveDsp
                  ? {
                      background: "rgba(52, 211, 153, 0.14)",
                      borderColor: "rgba(52, 211, 153, 0.55)",
                      color: "#34d399",
                    }
                  : {
                      opacity: 0.78,
                      color: "var(--text-muted)",
                    }
              }
              title={
                isLiveDsp
                  ? `Live Rust DSP active on ${meta.label} — 10-band EQ, Compressor & Enhancers are processing real audio`
                  : channel.id === "mic"
                    ? "Enable MON or Streamer Mode to audition live Mic EQ/DSP"
                    : "Volume/Pan/Ducking only — click to enable Sonar Virtual DSP Mode (via VB-Cable) for live 10-band EQ on playback apps"
              }
            >
              {isLiveDsp ? "● LIVE DSP" : "○ VOL ONLY"}
            </button>
          </div>

          {activeBand && (
            <div className="eq-band-readout">
              <label style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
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
                  <span style={{ fontFamily: "Consolas, monospace", color: accentColor }}>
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
          accentColor={accentColor}
          selectedBand={selectedBand}
          spectrumRef={spectrumRef}
          showSpectrum={showSpectrum}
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
                <span style={{ color: band.enabled ? accentColor : "#475569" }}>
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

      {/* Right Column: 2-Tab DSP Card (Dynamics | Space & AGC) */}
      <div className="dsp-module-card">
        <div className="dsp-card-tabs">
          <button
            type="button"
            className={`dsp-card-tab ${rightTab === "dynamics" ? "active" : ""}`}
            onClick={() => setRightTab("dynamics")}
          >
            Dynamics
            {(channel.compressor.enabled || channel.limiter.enabled) && (
              <span className="dsp-tab-dot" />
            )}
          </button>
          <button
            type="button"
            className={`dsp-card-tab ${rightTab === "space" ? "active" : ""}`}
            onClick={() => setRightTab("space")}
          >
            {channel.id === "mic" ? "Voice & AGC" : "Space & AGC"}
            {((channel.id === "mic"
              ? enhancer.deesser_enabled
              : enhancer.bass_boost_db > 0.1 ||
                Math.abs(enhancer.stereo_width - 1) > 0.05 ||
                spatial.enabled) ||
              leveler.enabled) && <span className="dsp-tab-dot" />}
          </button>
        </div>

        {rightTab === "dynamics" ? (
          <>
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

            <div className={`dsp-controls-group ${channel.compressor.enabled ? "" : "bypassed"}`}>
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
            </div>

            <div
              className="dsp-module-header"
              style={{
                marginTop: 3,
                paddingTop: 6,
                borderTop: "1px solid var(--border-subtle)",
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

            <div className={`dsp-controls-group ${channel.limiter.enabled ? "" : "bypassed"}`}>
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
          </>
        ) : (
          <>
            {/* Extra Real-Time DSP Enhancer: Mic De-Esser OR Playback Bass Boost + Stereo Width */}
            <div className="dsp-module-header">
              <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
                <Sparkles size={11} color={accentColor} />
                {channel.id === "mic" ? "De-Esser (6.5 kHz)" : "Tone & Space DSP"}
              </span>
              {channel.id === "mic" && (
                <button
                  className={`btn small ${enhancer.deesser_enabled ? "active" : ""}`}
                  onClick={() =>
                    onEnhancerChange({
                      ...enhancer,
                      deesser_enabled: !enhancer.deesser_enabled,
                    })
                  }
                >
                  <Power size={10} /> {enhancer.deesser_enabled ? "ON" : "OFF"}
                </button>
              )}
            </div>

            {channel.id === "mic" ? (
              <div className={`dsp-controls-group ${enhancer.deesser_enabled ? "" : "bypassed"}`}>
                <div className="param-row">
                  <div className="param-label">
                    <span>Sibilance Cut</span>
                    <span>{Math.round(enhancer.deesser_amount * 100)}%</span>
                  </div>
                  <input
                    type="range"
                    min={0}
                    max={1}
                    step={0.05}
                    value={enhancer.deesser_amount}
                    onChange={(e) =>
                      onEnhancerChange({
                        ...enhancer,
                        deesser_amount: parseFloat(e.target.value),
                      })
                    }
                    onDoubleClick={() =>
                      onEnhancerChange({ ...enhancer, deesser_amount: 0.45 })
                    }
                    title="Tames harsh S/T vocal sibilance · Double-click to reset (45%)"
                  />
                </div>
              </div>
            ) : (
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                <div className="param-row">
                  <div className="param-label">
                    <span>Bass Boost</span>
                    <span>+{enhancer.bass_boost_db.toFixed(1)} dB</span>
                  </div>
                  <input
                    type="range"
                    min={0}
                    max={12}
                    step={0.5}
                    value={enhancer.bass_boost_db}
                    onChange={(e) =>
                      onEnhancerChange({
                        ...enhancer,
                        bass_boost_db: parseFloat(e.target.value),
                      })
                    }
                    onDoubleClick={() =>
                      onEnhancerChange({ ...enhancer, bass_boost_db: 0 })
                    }
                    title="85 Hz sub-bass shelf enhancer · Double-click to reset (0 dB)"
                  />
                </div>
                <div className="param-row">
                  <div className="param-label">
                    <span>Stereo Width</span>
                    <span>{Math.round(enhancer.stereo_width * 100)}%</span>
                  </div>
                  <input
                    type="range"
                    min={0}
                    max={2}
                    step={0.05}
                    value={enhancer.stereo_width}
                    onChange={(e) =>
                      onEnhancerChange({
                        ...enhancer,
                        stereo_width: parseFloat(e.target.value),
                      })
                    }
                    onDoubleClick={() =>
                      onEnhancerChange({ ...enhancer, stereo_width: 1.0 })
                    }
                    title="Mid/Side spatial width (0% Mono · 100% Natural · 200% Wide)"
                  />
                </div>
              </div>
            )}

            {/* Per-Channel Headphone Spatial Audio (Playback channels only; OFF by default) */}
            {channel.id !== "mic" && (
              <>
                <div
                  className="dsp-module-header"
                  style={{
                    marginTop: 3,
                    paddingTop: 6,
                    borderTop: "1px solid var(--border-subtle)",
                  }}
                >
                  <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
                    <Compass size={11} color={spatial.enabled ? accentColor : "var(--text-muted)"} />
                    Spatial Audio
                  </span>
                  <button
                    className={`btn small ${spatial.enabled ? "active" : ""}`}
                    onClick={() =>
                      onSpatialChange({ ...spatial, enabled: !spatial.enabled })
                    }
                    title="Per-channel Headphone Virtual Stage & Binaural Crossfeed (bit-exact bypass when OFF)"
                  >
                    <Power size={10} /> {spatial.enabled ? "ON" : "OFF"}
                  </button>
                </div>

                <div className={`dsp-controls-group ${spatial.enabled ? "" : "bypassed"}`}>
                  <div className="spatial-mode-row">
                    {(
                      [
                        { id: "fps_wide_stage", label: "FPS Wide" },
                        { id: "studio_crossfeed", label: "Crossfeed" },
                        { id: "cinema", label: "Cinema" },
                      ] as { id: SpatialMode; label: string }[]
                    ).map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        className={`spatial-mode-pill ${spatial.mode === m.id ? "active" : ""}`}
                        onClick={() => onSpatialChange({ ...spatial, mode: m.id })}
                      >
                        {m.label}
                      </button>
                    ))}
                  </div>

                  <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                    <div className="param-row">
                      <div className="param-label">
                        <span>Immersion</span>
                        <span>{Math.round(spatial.immersion * 100)}%</span>
                      </div>
                      <input
                        type="range"
                        min={0}
                        max={1}
                        step={0.05}
                        value={spatial.immersion}
                        onChange={(e) =>
                          onSpatialChange({
                            ...spatial,
                            immersion: parseFloat(e.target.value),
                          })
                        }
                        onDoubleClick={() =>
                          onSpatialChange({ ...spatial, immersion: 0.55 })
                        }
                        title="Spatial stage width / crossfeed amount · Double-click to reset (55%)"
                      />
                    </div>
                    <div className="param-row">
                      <div className="param-label">
                        <span>Distance</span>
                        <span>{Math.round(spatial.distance * 100)}%</span>
                      </div>
                      <input
                        type="range"
                        min={0}
                        max={1}
                        step={0.05}
                        value={spatial.distance}
                        onChange={(e) =>
                          onSpatialChange({
                            ...spatial,
                            distance: parseFloat(e.target.value),
                          })
                        }
                        onDoubleClick={() =>
                          onSpatialChange({ ...spatial, distance: 0.35 })
                        }
                        title="Virtual speaker distance & early room reflections · Double-click to reset (35%)"
                      />
                    </div>
                  </div>
                </div>
              </>
            )}

            {/* Per-Channel Auto-Leveler (RMS AGC with Noise-Floor Freeze) */}
            <div
              className="dsp-module-header"
              style={{
                marginTop: 3,
                paddingTop: 6,
                borderTop: "1px solid var(--border-subtle)",
              }}
            >
              <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
                <Gauge size={11} color={leveler.enabled ? "#34d399" : accentColor} />
                Auto-Leveler (AGC)
              </span>
              <div style={{ display: "flex", alignItems: "center", gap: 5 }}>
                {leveler.enabled && (
                  <span
                    style={{
                      fontFamily: "Consolas, monospace",
                      fontSize: 10,
                      color:
                        levelerGainDb > 0.3
                          ? "#34d399"
                          : levelerGainDb < -0.3
                            ? "#fbbf24"
                            : "var(--text-muted)",
                    }}
                    title="Live Auto-Leveler gain adjustment"
                  >
                    {levelerGainDb > 0 ? "+" : ""}
                    {levelerGainDb.toFixed(1)} dB
                  </span>
                )}
                <button
                  className={`btn small ${leveler.enabled ? "active" : ""}`}
                  onClick={() =>
                    onLevelerChange({ ...leveler, enabled: !leveler.enabled })
                  }
                  title="Smoothly balances loud & quiet voices/videos while freezing on silence so room noise is never boosted"
                >
                  <Power size={10} /> {leveler.enabled ? "ON" : "OFF"}
                </button>
              </div>
            </div>

            <div className={`dsp-controls-group ${leveler.enabled ? "" : "bypassed"}`}>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                <div className="param-row">
                  <div className="param-label">
                    <span>Target</span>
                    <span>{leveler.target_db.toFixed(0)} dBFS</span>
                  </div>
                  <input
                    type="range"
                    min={-30}
                    max={-8}
                    step={1}
                    value={leveler.target_db}
                    onChange={(e) =>
                      onLevelerChange({
                        ...leveler,
                        target_db: parseFloat(e.target.value),
                      })
                    }
                    onDoubleClick={() =>
                      onLevelerChange({ ...leveler, target_db: -18 })
                    }
                    title="Target RMS loudness (-18 dBFS recommended for Chat & Media · double-click to reset)"
                  />
                </div>
                <div className="param-row">
                  <div className="param-label">
                    <span>Max Boost</span>
                    <span>+{leveler.max_boost_db.toFixed(0)} dB</span>
                  </div>
                  <input
                    type="range"
                    min={0}
                    max={18}
                    step={1}
                    value={leveler.max_boost_db}
                    onChange={(e) =>
                      onLevelerChange({
                        ...leveler,
                        max_boost_db: parseFloat(e.target.value),
                      })
                    }
                    onDoubleClick={() =>
                      onLevelerChange({ ...leveler, max_boost_db: 12 })
                    }
                    title="Maximum upward boost applied to quiet voices/tracks · double-click to reset (+12 dB)"
                  />
                </div>
              </div>
            </div>
          </>
        )}
      </div>
    </div>
  );
};
