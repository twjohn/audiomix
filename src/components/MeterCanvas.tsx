import React, { useEffect, useRef } from "react";
import { ChannelMeter, MeterFrame } from "../types/mixer";

interface MeterCanvasProps {
  meterRef: React.MutableRefObject<MeterFrame>;
  selector: (frame: MeterFrame) => ChannelMeter;
  width?: number;
  height?: number;
  orientation?: "vertical" | "horizontal";
  accentColor?: string;
}

const MIN_DB = -60;
const MAX_DB = 6;

function dbToRatio(db: number): number {
  if (!Number.isFinite(db) || db <= MIN_DB) return 0;
  return Math.max(0, Math.min(1, (db - MIN_DB) / (MAX_DB - MIN_DB)));
}

/**
 * 60 FPS HTML5 Canvas stereo peak/RMS + peak-hold meter.
 * Supports both tall vertical console bars and compact full-width horizontal bars,
 * reading directly from `meterRef` inside `requestAnimationFrame` (zero React re-renders).
 */
export const MeterCanvas: React.FC<MeterCanvasProps> = ({
  meterRef,
  selector,
  width = 26,
  height = 16,
  orientation = "vertical",
  accentColor = "#22d3ee",
}) => {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const selectorRef = useRef(selector);
  selectorRef.current = selector;

  useEffect(() => {
    const wrap = wrapRef.current;
    const canvas = canvasRef.current;
    if (!wrap || !canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const isHoriz = orientation === "horizontal";
    let cssW = isHoriz ? Math.max(60, wrap.clientWidth || 120) : width;
    let cssH = isHoriz ? Math.max(12, wrap.clientHeight || height) : Math.max(36, wrap.clientHeight || 120);
    let gradient: CanvasGradient;
    let themeColors = {
      bg: "#080b10",
      track: "#111723",
      clipIdle: "#1e293b",
      grid: "rgba(8, 11, 16, 0.65)",
    };

    const readThemeColors = () => {
      const s = getComputedStyle(document.documentElement);
      themeColors = {
        bg: s.getPropertyValue("--canvas-meter-bg").trim() || "#080b10",
        track: s.getPropertyValue("--canvas-meter-track").trim() || "#111723",
        clipIdle: s.getPropertyValue("--canvas-meter-clip-idle").trim() || "#1e293b",
        grid: s.getPropertyValue("--canvas-meter-grid").trim() || "rgba(8, 11, 16, 0.65)",
      };
    };

    readThemeColors();

    // Ballistic state (fast attack, ~300 ms / 20 dB decay = 66.7 dB/sec)
    let dispL = -96;
    let dispR = -96;
    let rmsL = -96;
    let rmsR = -96;
    let holdL = -96;
    let holdR = -96;
    let holdTimeL = 0;
    let holdTimeR = 0;
    let clipHold = 0;
    let lastTs = performance.now();
    let lastDraw = 0;
    let paintedIdle = false;
    let rafId = 0;

    const resize = () => {
      cssW = isHoriz
        ? Math.max(60, wrap.clientWidth || 120)
        : Math.max(18, wrap.clientWidth || width);
      cssH = isHoriz
        ? Math.max(12, wrap.clientHeight || height)
        : Math.max(36, wrap.clientHeight || 120);
      const dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(cssW * dpr);
      canvas.height = Math.round(cssH * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      gradient = isHoriz
        ? ctx.createLinearGradient(0, 0, cssW, 0)
        : ctx.createLinearGradient(0, cssH, 0, 0);
      gradient.addColorStop(0.0, "#059669");
      gradient.addColorStop(0.55, "#10b981");
      gradient.addColorStop(0.78, "#facc15");
      gradient.addColorStop(0.91, "#f97316");
      gradient.addColorStop(1.0, "#f43f5e");
      paintedIdle = false;
    };

    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(wrap);
    const mo = new MutationObserver(() => {
      readThemeColors();
      paintedIdle = false;
    });
    mo.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });

    const draw = (now: number) => {
      if (document.hidden) {
        rafId = 0;
        return;
      }
      // Cap canvas repaints to ~30 FPS (imperceptible for VU ballistics, cuts GPU/CPU load in half)
      if (lastDraw !== 0 && now - lastDraw < 32) {
        rafId = requestAnimationFrame(draw);
        return;
      }
      const dt = Math.min(0.08, Math.max(0.001, (now - lastTs) / 1000));
      lastTs = now;
      lastDraw = now;

      const dpr = window.devicePixelRatio || 1;
      const targetW = Math.round(cssW * dpr);
      const targetH = Math.round(cssH * dpr);
      if (canvas.width !== targetW || canvas.height !== targetH) {
        canvas.width = targetW;
        canvas.height = targetH;
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        paintedIdle = false;
      }

      const m = selectorRef.current(meterRef.current);
      const isSignalSilent =
        m.peak_l_db <= MIN_DB &&
        m.peak_r_db <= MIN_DB &&
        m.rms_l_db <= MIN_DB &&
        m.rms_r_db <= MIN_DB &&
        !m.clipping;
      const isBallisticSettled =
        dispL <= MIN_DB &&
        dispR <= MIN_DB &&
        rmsL <= MIN_DB + 0.5 &&
        rmsR <= MIN_DB + 0.5 &&
        holdL <= MIN_DB + 0.5 &&
        holdR <= MIN_DB + 0.5 &&
        clipHold <= 0;

      if (isSignalSilent && isBallisticSettled && paintedIdle) {
        rafId = requestAnimationFrame(draw);
        return;
      }

      const decayRateDbPerSec = 20.0 / 0.3;

      if (m.peak_l_db >= dispL) {
        dispL = m.peak_l_db;
      } else {
        dispL = Math.max(m.peak_l_db, dispL - decayRateDbPerSec * dt);
      }
      if (m.peak_r_db >= dispR) {
        dispR = m.peak_r_db;
      } else {
        dispR = Math.max(m.peak_r_db, dispR - decayRateDbPerSec * dt);
      }

      rmsL += (m.rms_l_db - rmsL) * Math.min(1, dt * 18);
      rmsR += (m.rms_r_db - rmsR) * Math.min(1, dt * 18);

      if (m.peak_l_db >= holdL) {
        holdL = m.peak_l_db;
        holdTimeL = 1.5;
      } else if (holdTimeL > 0) {
        holdTimeL -= dt;
      } else {
        holdL = Math.max(-96, holdL - 32 * dt);
      }

      if (m.peak_r_db >= holdR) {
        holdR = m.peak_r_db;
        holdTimeR = 1.5;
      } else if (holdTimeR > 0) {
        holdTimeR -= dt;
      } else {
        holdR = Math.max(-96, holdR - 32 * dt);
      }

      if (m.clipping) {
        clipHold = 1.2;
      } else if (clipHold > 0) {
        clipHold -= dt;
      }

      paintedIdle =
        isSignalSilent &&
        dispL <= MIN_DB &&
        dispR <= MIN_DB &&
        rmsL <= MIN_DB + 0.5 &&
        rmsR <= MIN_DB + 0.5 &&
        holdL <= MIN_DB + 0.5 &&
        holdR <= MIN_DB + 0.5 &&
        clipHold <= 0;

      ctx.clearRect(0, 0, cssW, cssH);
      ctx.fillStyle = themeColors.bg;
      ctx.fillRect(0, 0, cssW, cssH);

      if (isHoriz) {
        const clipW = 5;
        const barLeft = 2;
        const barLen = Math.max(20, cssW - clipW - 7);
        const barH = Math.max(3, Math.floor((cssH - 6) / 2));
        const yL = 2;
        const yR = yL + barH + 2;

        // Right-edge clip LED
        ctx.fillStyle = clipHold > 0 ? "#f43f5e" : themeColors.clipIdle;
        ctx.fillRect(cssW - clipW - 1, 2, clipW, cssH - 4);

        // Recessed stereo tracks (L top, R bottom)
        ctx.fillStyle = themeColors.track;
        ctx.fillRect(barLeft, yL, barLen, barH);
        ctx.fillRect(barLeft, yR, barLen, barH);

        // Peak bars
        const wL = dbToRatio(dispL) * barLen;
        const wR = dbToRatio(dispR) * barLen;
        ctx.fillStyle = gradient;
        if (wL > 0.5) ctx.fillRect(barLeft, yL, wL, barH);
        if (wR > 0.5) ctx.fillRect(barLeft, yR, wR, barH);

        // RMS hairline
        const rWL = dbToRatio(rmsL) * barLen;
        const rWR = dbToRatio(rmsR) * barLen;
        ctx.fillStyle = "rgba(255, 255, 255, 0.24)";
        if (rWL > 1) ctx.fillRect(barLeft + rWL, yL, 1.5, barH);
        if (rWR > 1) ctx.fillRect(barLeft + rWR, yR, 1.5, barH);

        // Peak-hold ticks
        const holdXL = barLeft + dbToRatio(holdL) * barLen;
        const holdXR = barLeft + dbToRatio(holdR) * barLen;
        ctx.fillStyle = holdL > -1 ? "#fda4af" : accentColor;
        if (holdL > MIN_DB + 0.5) {
          ctx.fillRect(Math.min(barLeft + barLen - 2, holdXL), yL, 2, barH);
        }
        ctx.fillStyle = holdR > -1 ? "#fda4af" : accentColor;
        if (holdR > MIN_DB + 0.5) {
          ctx.fillRect(Math.min(barLeft + barLen - 2, holdXR), yR, 2, barH);
        }

        // Segment grid lines
        ctx.fillStyle = themeColors.grid;
        for (const tickDb of [0, -6, -12, -24, -36, -48]) {
          const tx = Math.round(barLeft + dbToRatio(tickDb) * barLen);
          ctx.fillRect(tx, 2, tickDb === 0 ? 1.5 : 1, cssH - 4);
        }
      } else {
        const topClipH = 5;
        const barTop = topClipH + 3;
        const barH = Math.max(10, cssH - barTop - 2);
        const barW = Math.max(4, Math.floor((cssW - 7) / 2));
        const xL = 2;
        const xR = xL + barW + 3;

        // Clip LED header
        ctx.fillStyle = clipHold > 0 ? "#f43f5e" : themeColors.clipIdle;
        ctx.fillRect(xL, 1, cssW - 4, topClipH);

        // Recessed stereo meter tracks
        ctx.fillStyle = themeColors.track;
        ctx.fillRect(xL, barTop, barW, barH);
        ctx.fillRect(xR, barTop, barW, barH);

        // Peak bars
        const hL = dbToRatio(dispL) * barH;
        const hR = dbToRatio(dispR) * barH;
        ctx.fillStyle = gradient;
        if (hL > 0.5) {
          ctx.fillRect(xL, barTop + barH - hL, barW, hL);
        }
        if (hR > 0.5) {
          ctx.fillRect(xR, barTop + barH - hR, barW, hR);
        }

        // RMS hairline indicator
        const rHL = dbToRatio(rmsL) * barH;
        const rHR = dbToRatio(rmsR) * barH;
        ctx.fillStyle = "rgba(255, 255, 255, 0.24)";
        if (rHL > 1) ctx.fillRect(xL, barTop + barH - rHL, barW, 1.5);
        if (rHR > 1) ctx.fillRect(xR, barTop + barH - rHR, barW, 1.5);

        // Peak-hold ticks
        const holdYL = barTop + barH - dbToRatio(holdL) * barH;
        const holdYR = barTop + barH - dbToRatio(holdR) * barH;
        ctx.fillStyle = holdL > -1 ? "#fda4af" : accentColor;
        if (holdL > MIN_DB + 0.5) {
          ctx.fillRect(xL, Math.max(barTop, holdYL - 1), barW, 2);
        }
        ctx.fillStyle = holdR > -1 ? "#fda4af" : accentColor;
        if (holdR > MIN_DB + 0.5) {
          ctx.fillRect(xR, Math.max(barTop, holdYR - 1), barW, 2);
        }

        // Segment grid lines
        ctx.fillStyle = themeColors.grid;
        for (const tickDb of [0, -6, -12, -24, -36, -48]) {
          const ty = Math.round(barTop + barH - dbToRatio(tickDb) * barH);
          ctx.fillRect(xL, ty, cssW - 4, tickDb === 0 ? 1.5 : 1);
        }
      }

      rafId = requestAnimationFrame(draw);
    };

    const startLoop = () => {
      if (!document.hidden && rafId === 0) {
        lastTs = performance.now();
        lastDraw = 0;
        paintedIdle = false;
        rafId = requestAnimationFrame(draw);
      }
    };

    const onVisibilityChange = () => {
      if (document.hidden) {
        if (rafId !== 0) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
      } else {
        startLoop();
      }
    };

    document.addEventListener("visibilitychange", onVisibilityChange);
    startLoop();
    return () => {
      document.removeEventListener("visibilitychange", onVisibilityChange);
      if (rafId !== 0) cancelAnimationFrame(rafId);
      ro.disconnect();
      mo.disconnect();
    };
  }, [meterRef, width, height, orientation, accentColor]);

  return (
    <div
      ref={wrapRef}
      className={`meter-canvas-wrap ${orientation === "horizontal" ? "horizontal" : ""}`}
      style={orientation === "horizontal" ? { width: "100%", height } : { width }}
    >
      <canvas ref={canvasRef} className="meter-canvas-el" />
    </div>
  );
};
