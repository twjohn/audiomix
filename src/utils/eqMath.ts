import { EqBandConfig } from "../types/mixer";

interface BiquadCoeffs {
  b0: number;
  b1: number;
  b2: number;
  a1: number;
  a2: number;
}

const BYPASS: BiquadCoeffs = { b0: 1, b1: 0, b2: 0, a1: 0, a2: 0 };

/**
 * Exact RBJ Audio EQ Cookbook coefficients matching `crates/audio-engine/src/dsp/biquad.rs`
 * so the interactive EQ canvas reflects the exact DSP transfer function.
 */
export function computeBiquadCoeffs(
  band: EqBandConfig,
  sampleRate: number
): BiquadCoeffs {
  if (!band.enabled) return BYPASS;

  const sr = Math.max(8000, sampleRate);
  const freq = Math.max(20, Math.min(sr * 0.46, band.freq_hz));
  const q = Math.max(0.15, Math.min(18, band.q));
  const gainDb = Math.max(-24, Math.min(24, band.gain_db));

  const w0 = (2 * Math.PI * freq) / sr;
  const cosW0 = Math.cos(w0);
  const sinW0 = Math.sin(w0);
  const alpha = sinW0 / (2 * q);
  const A = Math.pow(10, gainDb / 40);

  let b0 = 1,
    b1 = 0,
    b2 = 0,
    a0 = 1,
    a1 = 0,
    a2 = 0;

  switch (band.filter_type) {
    case "low_pass":
      b0 = (1 - cosW0) * 0.5;
      b1 = 1 - cosW0;
      b2 = (1 - cosW0) * 0.5;
      a0 = 1 + alpha;
      a1 = -2 * cosW0;
      a2 = 1 - alpha;
      break;
    case "high_pass":
      b0 = (1 + cosW0) * 0.5;
      b1 = -(1 + cosW0);
      b2 = (1 + cosW0) * 0.5;
      a0 = 1 + alpha;
      a1 = -2 * cosW0;
      a2 = 1 - alpha;
      break;
    case "peaking":
      b0 = 1 + alpha * A;
      b1 = -2 * cosW0;
      b2 = 1 - alpha * A;
      a0 = 1 + alpha / A;
      a1 = -2 * cosW0;
      a2 = 1 - alpha / A;
      break;
    case "low_shelf": {
      const s = 2 * Math.sqrt(A) * alpha;
      b0 = A * (A + 1 - (A - 1) * cosW0 + s);
      b1 = 2 * A * (A - 1 - (A + 1) * cosW0);
      b2 = A * (A + 1 - (A - 1) * cosW0 - s);
      a0 = A + 1 + (A - 1) * cosW0 + s;
      a1 = -2 * (A - 1 + (A + 1) * cosW0);
      a2 = A + 1 + (A - 1) * cosW0 - s;
      break;
    }
    case "high_shelf": {
      const s = 2 * Math.sqrt(A) * alpha;
      b0 = A * (A + 1 + (A - 1) * cosW0 + s);
      b1 = -2 * A * (A - 1 + (A + 1) * cosW0);
      b2 = A * (A + 1 + (A - 1) * cosW0 - s);
      a0 = A + 1 - (A - 1) * cosW0 + s;
      a1 = 2 * (A - 1 - (A + 1) * cosW0);
      a2 = A + 1 - (A - 1) * cosW0 - s;
      break;
    }
  }

  if (Math.abs(a0) < 1e-12 || !Number.isFinite(a0)) return BYPASS;
  const inv = 1 / a0;
  return {
    b0: b0 * inv,
    b1: b1 * inv,
    b2: b2 * inv,
    a1: a1 * inv,
    a2: a2 * inv,
  };
}

export function bandMagnitudeDb(
  coeffs: BiquadCoeffs,
  freqHz: number,
  sampleRate: number
): number {
  const w = (2 * Math.PI * freqHz) / sampleRate;
  const cosW = Math.cos(w);
  const sinW = Math.sin(w);
  const cos2W = Math.cos(2 * w);
  const sin2W = Math.sin(2 * w);

  const numRe = coeffs.b0 + coeffs.b1 * cosW + coeffs.b2 * cos2W;
  const numIm = -(coeffs.b1 * sinW + coeffs.b2 * sin2W);
  const denRe = 1 + coeffs.a1 * cosW + coeffs.a2 * cos2W;
  const denIm = -(coeffs.a1 * sinW + coeffs.a2 * sin2W);

  const numSq = numRe * numRe + numIm * numIm;
  const denSq = Math.max(1e-18, denRe * denRe + denIm * denIm);
  return 10 * Math.log10(Math.max(1e-12, numSq / denSq));
}

export function combinedMagnitudeDb(
  bands: EqBandConfig[],
  freqHz: number,
  sampleRate: number
): number {
  let total = 0;
  for (const band of bands) {
    if (!band.enabled) continue;
    total += bandMagnitudeDb(computeBiquadCoeffs(band, sampleRate), freqHz, sampleRate);
  }
  return total;
}

export const EQ_MIN_FREQ = 20;
export const EQ_MAX_FREQ = 20000;
export const EQ_MIN_DB = -18;
export const EQ_MAX_DB = 18;

export function freqToNormX(freq: number): number {
  const clamped = Math.max(EQ_MIN_FREQ, Math.min(EQ_MAX_FREQ, freq));
  return Math.log10(clamped / EQ_MIN_FREQ) / Math.log10(EQ_MAX_FREQ / EQ_MIN_FREQ);
}

export function normXToFreq(normX: number): number {
  const x = Math.max(0, Math.min(1, normX));
  return EQ_MIN_FREQ * Math.pow(EQ_MAX_FREQ / EQ_MIN_FREQ, x);
}

export function dbToNormY(db: number): number {
  const clamped = Math.max(EQ_MIN_DB, Math.min(EQ_MAX_DB, db));
  return 1 - (clamped - EQ_MIN_DB) / (EQ_MAX_DB - EQ_MIN_DB);
}

export function normYToDb(normY: number): number {
  const y = Math.max(0, Math.min(1, normY));
  return EQ_MAX_DB - y * (EQ_MAX_DB - EQ_MIN_DB);
}
