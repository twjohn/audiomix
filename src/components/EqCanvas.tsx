import React, { useEffect, useRef } from "react";
import { EqBandConfig } from "../types/mixer";
import {
  bandMagnitudeDb,
  combinedMagnitudeDb,
  computeBiquadCoeffs,
  dbToNormY,
  freqToNormX,
  normXToFreq,
  normYToDb,
} from "../utils/eqMath";

interface EqCanvasProps {
  bands: EqBandConfig[];
  enabled: boolean;
  sampleRate: number;
  accentColor: string;
  selectedBand: number;
  spectrumRef?: React.MutableRefObject<number[]>;
  showSpectrum?: boolean;
  onSelectBand: (index: number) => void;
  onChangeBand: (index: number, next: EqBandConfig) => void;
}

const BAND_COLORS = [
  "#94a3b8",
  "#38bdf8",
  "#22d3ee",
  "#2dd4bf",
  "#34d399",
  "#a3e635",
  "#fbbf24",
  "#fb923c",
  "#f472b6",
  "#c084fc",
];
const GRID_FREQS = [30, 60, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const GRID_DBS = [-12, -6, 0, 6, 12];

export const EqCanvas: React.FC<EqCanvasProps> = ({
  bands,
  enabled,
  sampleRate,
  accentColor,
  selectedBand,
  spectrumRef,
  showSpectrum = true,
  onSelectBand,
  onChangeBand,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const dragIndexRef = useRef<number | null>(null);
  const dispBinsRef = useRef<number[]>(new Array(64).fill(-72));

  useEffect(() => {
    const canvas = canvasRef.current;
    const box = containerRef.current;
    if (!canvas || !box) return;

    let cssW = Math.max(200, Math.floor(box.clientWidth));
    let cssH = Math.max(80, Math.floor(box.clientHeight));
    let themeVars = {
      bgCol: "#080b11",
      gridCol: "rgba(148, 163, 184, 0.1)",
      zeroCol: "rgba(226, 232, 240, 0.25)",
      labelCol: "rgba(148, 163, 184, 0.5)",
      fillCol: "rgba(56, 189, 248, 0.09)",
      nodeRing: "#0b0f17",
      nodeSel: "#ffffff",
      nodeText: "#0b0f17",
    };

    const readTheme = () => {
      const styles = getComputedStyle(document.documentElement);
      const cssVar = (name: string, fallback: string) =>
        styles.getPropertyValue(name).trim() || fallback;
      themeVars = {
        bgCol: cssVar("--canvas-eq-bg", "#080b11"),
        gridCol: cssVar("--canvas-eq-grid", "rgba(148, 163, 184, 0.1)"),
        zeroCol: cssVar("--canvas-eq-zero", "rgba(226, 232, 240, 0.25)"),
        labelCol: cssVar("--canvas-eq-label", "rgba(148, 163, 184, 0.5)"),
        fillCol: cssVar("--canvas-eq-fill", "rgba(56, 189, 248, 0.09)"),
        nodeRing: cssVar("--canvas-eq-node-ring", "#0b0f17"),
        nodeSel: cssVar("--canvas-eq-node-sel", "#ffffff"),
        nodeText: cssVar("--canvas-eq-node-text", "#0b0f17"),
      };
    };

    const resize = () => {
      cssW = Math.max(200, Math.floor(box.clientWidth));
      cssH = Math.max(80, Math.floor(box.clientHeight));
      const dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(cssW * dpr);
      canvas.height = Math.round(cssH * dpr);
    };

    readTheme();
    resize();

    let paintedFlat = false;

    const drawFrame = (force = false) => {
      const w = cssW;
      const h = cssH;
      const dpr = window.devicePixelRatio || 1;
      const targetW = Math.round(w * dpr);
      const targetH = Math.round(h * dpr);
      if (canvas.width !== targetW || canvas.height !== targetH) {
        canvas.width = targetW;
        canvas.height = targetH;
        force = true;
      }

      // Advance RTA smoothing first so we can skip redrawing static silence completely
      let hasVisible = false;
      if (showSpectrum && spectrumRef) {
        const target = spectrumRef.current;
        const disp = dispBinsRef.current;
        const n = Math.min(disp.length, target.length);
        for (let i = 0; i < n; i++) {
          const t = target[i] ?? -72;
          const prev = disp[i];
          const next = t >= prev ? prev + (t - prev) * 0.48 : prev + (t - prev) * 0.22;
          disp[i] = next;
          if (next > -71.2) hasVisible = true;
        }
      }
      if (!force && !hasVisible && paintedFlat) {
        return;
      }
      paintedFlat = !hasVisible;

      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      const {
        bgCol,
        gridCol,
        zeroCol,
        labelCol,
        fillCol,
        nodeRing,
        nodeSel,
        nodeText,
      } = themeVars;

      // Background
      ctx.fillStyle = bgCol;
      ctx.fillRect(0, 0, w, h);

      // Real-time 64-bin FFT Spectrum Analyzer (20 Hz .. 20 kHz, -72 .. 0 dBFS)
      if (showSpectrum && spectrumRef && hasVisible) {
        const disp = dispBinsRef.current;
        const n = disp.length;
        if (n > 1) {
          const topPad = 6;
          const usableH = Math.max(10, h - topPad);
          const dbToSpecY = (db: number) => {
            const norm = Math.max(0, Math.min(1, (db + 72) / 72));
            return h - norm * usableH;
          };

          ctx.beginPath();
          ctx.moveTo(0, h);
          const firstY = dbToSpecY(disp[0]);
          ctx.lineTo(0, firstY);
          for (let i = 0; i < n - 1; i++) {
            const x0 = (i / (n - 1)) * w;
            const y0 = dbToSpecY(disp[i]);
            const x1 = ((i + 1) / (n - 1)) * w;
            const y1 = dbToSpecY(disp[i + 1]);
            const mx = (x0 + x1) * 0.5;
            const my = (y0 + y1) * 0.5;
            ctx.quadraticCurveTo(x0, y0, mx, my);
          }
          ctx.lineTo(w, dbToSpecY(disp[n - 1]));
          ctx.lineTo(w, h);
          ctx.closePath();

          const grad = ctx.createLinearGradient(0, topPad, 0, h);
          grad.addColorStop(0, `${accentColor}44`);
          grad.addColorStop(0.55, `${accentColor}22`);
          grad.addColorStop(1, `${accentColor}05`);
          ctx.fillStyle = grad;
          ctx.fill();

          // Subtle top contour line
          ctx.beginPath();
          ctx.moveTo(0, firstY);
          for (let i = 0; i < n - 1; i++) {
            const x0 = (i / (n - 1)) * w;
            const y0 = dbToSpecY(disp[i]);
            const x1 = ((i + 1) / (n - 1)) * w;
            const y1 = dbToSpecY(disp[i + 1]);
            ctx.quadraticCurveTo(x0, y0, (x0 + x1) * 0.5, (y0 + y1) * 0.5);
          }
          ctx.lineTo(w, dbToSpecY(disp[n - 1]));
          ctx.strokeStyle = `${accentColor}66`;
          ctx.lineWidth = 1.1;
          ctx.stroke();
        }
      }

      // Vertical logarithmic frequency grid
      ctx.font = "10px Consolas, monospace";
      for (const f of GRID_FREQS) {
        const x = Math.round(freqToNormX(f) * w) + 0.5;
        ctx.strokeStyle = gridCol;
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(x, 0);
        ctx.lineTo(x, h);
        ctx.stroke();

        ctx.fillStyle = labelCol;
        const label = f >= 1000 ? `${f / 1000}k` : `${f}`;
        ctx.fillText(label, x + 3, h - 5);
      }

      // Horizontal dB grid
      for (const db of GRID_DBS) {
        const y = Math.round(dbToNormY(db) * h) + 0.5;
        ctx.strokeStyle = db === 0 ? zeroCol : gridCol;
        ctx.lineWidth = db === 0 ? 1.2 : 1;
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(w, y);
        ctx.stroke();

        ctx.fillStyle = labelCol;
        ctx.fillText(`${db > 0 ? "+" : ""}${db}`, 4, y - 3);
      }

      // Draw selected band individual curve
      const sel = bands[selectedBand];
      if (sel && sel.enabled && enabled) {
        const coeffs = computeBiquadCoeffs(sel, sampleRate);
        ctx.beginPath();
        const zeroY = dbToNormY(0) * h;
        ctx.moveTo(0, zeroY);
        for (let px = 0; px <= w; px += 3) {
          const freq = normXToFreq(px / w);
          const mag = bandMagnitudeDb(coeffs, freq, sampleRate);
          ctx.lineTo(px, dbToNormY(mag) * h);
        }
        ctx.lineTo(w, zeroY);
        ctx.closePath();
        ctx.fillStyle = fillCol;
        ctx.fill();
      }

      // Combined magnitude curve
      ctx.beginPath();
      for (let px = 0; px <= w; px += 2) {
        const freq = normXToFreq(px / w);
        const mag = enabled ? combinedMagnitudeDb(bands, freq, sampleRate) : 0;
        const y = dbToNormY(mag) * h;
        if (px === 0) ctx.moveTo(px, y);
        else ctx.lineTo(px, y);
      }
      ctx.strokeStyle = enabled ? accentColor : "rgba(148, 163, 184, 0.35)";
      ctx.lineWidth = 2.2;
      ctx.stroke();

      // Subtle fill under combined curve relative to 0 dB
      const zeroY = dbToNormY(0) * h;
      ctx.lineTo(w, zeroY);
      ctx.lineTo(0, zeroY);
      ctx.closePath();
      ctx.fillStyle = enabled ? fillCol : "rgba(148, 163, 184, 0.03)";
      ctx.fill();

      // Draggable band control nodes
      bands.forEach((band, idx) => {
        const x = freqToNormX(band.freq_hz) * w;
        const y =
          band.filter_type === "high_pass" || band.filter_type === "low_pass"
            ? zeroY
            : dbToNormY(band.gain_db) * h;
        const isSel = idx === selectedBand;
        const col = BAND_COLORS[idx % BAND_COLORS.length];

        ctx.beginPath();
        ctx.arc(x, y, isSel ? 7.5 : 5.5, 0, Math.PI * 2);
        ctx.fillStyle = band.enabled && enabled ? col : "#64748b";
        ctx.fill();
        ctx.lineWidth = isSel ? 2.5 : 1.5;
        ctx.strokeStyle = isSel ? nodeSel : nodeRing;
        ctx.stroke();

        ctx.fillStyle = nodeText;
        ctx.font = "bold 9px Inter, sans-serif";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(`${idx + 1}`, x, y + 0.5);
        ctx.textAlign = "left";
        ctx.textBaseline = "alphabetic";
      });
    };

    const ro = new ResizeObserver(() => {
      resize();
      paintedFlat = false;
      drawFrame(true);
    });
    ro.observe(box);
    const mo = new MutationObserver(() => {
      readTheme();
      paintedFlat = false;
      drawFrame(true);
    });
    mo.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });

    let rafId = 0;
    let lastDraw = 0;

    const tick = (now: number) => {
      if (document.hidden) {
        rafId = 0;
        return;
      }
      // Cap RTA redraws to ~24 FPS (backend emits FFT at ~20 Hz)
      if (lastDraw === 0 || now - lastDraw >= 40) {
        lastDraw = now;
        drawFrame(false);
      }
      rafId = requestAnimationFrame(tick);
    };

    const startRta = () => {
      if (showSpectrum && spectrumRef) {
        drawFrame(true);
        if (!document.hidden && rafId === 0) {
          lastDraw = 0;
          rafId = requestAnimationFrame(tick);
        }
      } else {
        drawFrame(true);
      }
    };

    const onVisibilityChange = () => {
      if (document.hidden) {
        if (rafId !== 0) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
      } else {
        startRta();
      }
    };

    document.addEventListener("visibilitychange", onVisibilityChange);
    startRta();

    return () => {
      document.removeEventListener("visibilitychange", onVisibilityChange);
      if (rafId) cancelAnimationFrame(rafId);
      ro.disconnect();
      mo.disconnect();
    };
  }, [bands, enabled, sampleRate, accentColor, selectedBand, spectrumRef, showSpectrum]);

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;
    const zeroY = dbToNormY(0) * rect.height;

    let closest = -1;
    let bestDist = 24;
    bands.forEach((band, idx) => {
      const bx = freqToNormX(band.freq_hz) * rect.width;
      const by =
        band.filter_type === "high_pass" || band.filter_type === "low_pass"
          ? zeroY
          : dbToNormY(band.gain_db) * rect.height;
      const d = Math.hypot(mx - bx, my - by);
      if (d < bestDist) {
        bestDist = d;
        closest = idx;
      }
    });

    if (closest >= 0) {
      dragIndexRef.current = closest;
      onSelectBand(closest);
      canvas.setPointerCapture(e.pointerId);
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const idx = dragIndexRef.current;
    if (idx === null) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const normX = (e.clientX - rect.left) / rect.width;
    const normY = (e.clientY - rect.top) / rect.height;

    const current = bands[idx];
    const nextFreq = Math.round(normXToFreq(normX));
    const nextGain =
      current.filter_type === "high_pass" || current.filter_type === "low_pass"
        ? 0
        : Math.round(normYToDb(normY) * 10) / 10;

    onChangeBand(idx, {
      ...current,
      enabled: true,
      freq_hz: Math.max(20, Math.min(18000, nextFreq)),
      gain_db: Math.max(-18, Math.min(18, nextGain)),
    });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (dragIndexRef.current !== null) {
      dragIndexRef.current = null;
      const canvas = canvasRef.current;
      if (canvas && canvas.hasPointerCapture(e.pointerId)) {
        canvas.releasePointerCapture(e.pointerId);
      }
    }
  };

  const handlePointerCancel = () => {
    dragIndexRef.current = null;
  };

  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    e.preventDefault();
    const current = bands[selectedBand];
    if (!current) return;
    const delta = e.deltaY < 0 ? 0.15 : -0.15;
    const nextQ = Math.max(
      0.25,
      Math.min(10, Math.round((current.q + delta) * 100) / 100)
    );
    onChangeBand(selectedBand, { ...current, q: nextQ });
  };

  return (
    <div ref={containerRef} className="eq-canvas-box">
      <canvas
        ref={canvasRef}
        className="eq-canvas-el"
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerCancel}
        onLostPointerCapture={handlePointerCancel}
        onWheel={handleWheel}
        title="Drag nodes to adjust frequency & gain; scroll wheel adjusts Q"
      />
    </div>
  );
};
