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
  onSelectBand,
  onChangeBand,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const dragIndexRef = useRef<number | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const box = containerRef.current;
    if (!canvas || !box) return;

    const render = () => {
      const w = Math.max(200, Math.floor(box.clientWidth));
      const h = Math.max(80, Math.floor(box.clientHeight));
      const dpr = window.devicePixelRatio || 1;
      // Only update the backing bitmap dimensions; CSS `inset: 0; width: 100%; height: 100%`
      // keeps layout strictly bounded so the canvas never pushes sibling flex elements out of bounds.
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);

      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      const styles = getComputedStyle(document.documentElement);
      const cssVar = (name: string, fallback: string) =>
        styles.getPropertyValue(name).trim() || fallback;

      const bgCol = cssVar("--canvas-eq-bg", "#080b11");
      const gridCol = cssVar("--canvas-eq-grid", "rgba(148, 163, 184, 0.1)");
      const zeroCol = cssVar("--canvas-eq-zero", "rgba(226, 232, 240, 0.25)");
      const labelCol = cssVar("--canvas-eq-label", "rgba(148, 163, 184, 0.5)");
      const fillCol = cssVar("--canvas-eq-fill", "rgba(56, 189, 248, 0.09)");
      const nodeRing = cssVar("--canvas-eq-node-ring", "#0b0f17");
      const nodeSel = cssVar("--canvas-eq-node-sel", "#ffffff");
      const nodeText = cssVar("--canvas-eq-node-text", "#0b0f17");

      // Background
      ctx.fillStyle = bgCol;
      ctx.fillRect(0, 0, w, h);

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

    render();
    const ro = new ResizeObserver(render);
    ro.observe(box);
    const mo = new MutationObserver(render);
    mo.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });
    return () => {
      ro.disconnect();
      mo.disconnect();
    };
  }, [bands, enabled, sampleRate, accentColor, selectedBand]);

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
      canvasRef.current?.releasePointerCapture(e.pointerId);
    }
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
        onWheel={handleWheel}
        title="Drag nodes to adjust frequency & gain; scroll wheel adjusts Q"
      />
    </div>
  );
};
