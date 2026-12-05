// Pure view math for the graph canvas: world <-> screen transforms, pan/zoom, grid steps.
// No expression parsing or evaluation lives here (that is the API's job).
import type { Viewport } from '../api/types';

export interface Size {
  w: number;
  h: number;
}

export const DEFAULT_HOME: Viewport = { xmin: -10, xmax: 10, ymin: -6.25, ymax: 6.25 };
const MAX_ABS = 1e12;
const MIN_SPAN = 1e-9;

/** Contain-fit `home` into a canvas of `size` with equal unit scale on both axes. */
export function fit(home: Viewport, size: Size): Viewport {
  const w = Math.max(1, size.w);
  const h = Math.max(1, size.h);
  const s = Math.max((home.xmax - home.xmin) / w, (home.ymax - home.ymin) / h);
  const cx = (home.xmin + home.xmax) / 2;
  const cy = (home.ymin + home.ymax) / 2;
  return { xmin: cx - (s * w) / 2, xmax: cx + (s * w) / 2, ymin: cy - (s * h) / 2, ymax: cy + (s * h) / 2 };
}

/** Keep centre and units-per-pixel when the canvas changes size. */
export function resize(v: Viewport, from: Size, to: Size): Viewport {
  if (from.w <= 0 || from.h <= 0) return v;
  const ux = (v.xmax - v.xmin) / from.w;
  const uy = (v.ymax - v.ymin) / from.h;
  const cx = (v.xmin + v.xmax) / 2;
  const cy = (v.ymin + v.ymax) / 2;
  return { xmin: cx - (ux * to.w) / 2, xmax: cx + (ux * to.w) / 2, ymin: cy - (uy * to.h) / 2, ymax: cy + (uy * to.h) / 2 };
}

export class Projection {
  readonly kx: number;
  readonly ky: number;
  constructor(
    readonly v: Viewport,
    readonly size: Size,
  ) {
    this.kx = size.w / (v.xmax - v.xmin);
    this.ky = size.h / (v.ymax - v.ymin);
  }
  sx(x: number): number {
    return (x - this.v.xmin) * this.kx;
  }
  sy(y: number): number {
    return (this.v.ymax - y) * this.ky;
  }
  wx(px: number): number {
    return this.v.xmin + px / this.kx;
  }
  wy(py: number): number {
    return this.v.ymax - py / this.ky;
  }
}

function clampView(v: Viewport, fallback: Viewport): Viewport {
  const ok =
    [v.xmin, v.xmax, v.ymin, v.ymax].every((n) => Number.isFinite(n) && Math.abs(n) <= MAX_ABS) &&
    v.xmax - v.xmin >= MIN_SPAN &&
    v.ymax - v.ymin >= MIN_SPAN;
  return ok ? v : fallback;
}

/** Drag by pixels: content follows the pointer. */
export function pan(v: Viewport, dxPx: number, dyPx: number, size: Size): Viewport {
  const ux = (v.xmax - v.xmin) / size.w;
  const uy = (v.ymax - v.ymin) / size.h;
  return clampView({ xmin: v.xmin - dxPx * ux, xmax: v.xmax - dxPx * ux, ymin: v.ymin + dyPx * uy, ymax: v.ymax + dyPx * uy }, v);
}

/** Zoom about a screen point; factor > 1 zooms in. */
export function zoomAt(v: Viewport, factor: number, px: number, py: number, size: Size): Viewport {
  const p = new Projection(v, size);
  const wx = p.wx(px);
  const wy = p.wy(py);
  return clampView(
    { xmin: wx - (wx - v.xmin) / factor, xmax: wx + (v.xmax - wx) / factor, ymin: wy - (wy - v.ymin) / factor, ymax: wy + (v.ymax - wy) / factor },
    v,
  );
}

/** Grow a viewport by `frac` of its span on every side (pre-fetch margin for smooth panning). */
export function pad(v: Viewport, frac: number): Viewport {
  const dx = (v.xmax - v.xmin) * frac;
  const dy = (v.ymax - v.ymin) * frac;
  return { xmin: v.xmin - dx, xmax: v.xmax + dx, ymin: v.ymin - dy, ymax: v.ymax + dy };
}

/** True when `inner` lies within `outer`. */
export function contains(outer: Viewport, inner: Viewport): boolean {
  return inner.xmin >= outer.xmin && inner.xmax <= outer.xmax && inner.ymin >= outer.ymin && inner.ymax <= outer.ymax;
}

/** Major grid step on 1/2/5 multiples whose on-screen spacing is closest to ~90px. */
export function gridStep(unitsPerPx: number, targetPx = 90): number {
  const raw = unitsPerPx * targetPx;
  const exp = Math.floor(Math.log10(raw));
  let best = 1;
  let bestErr = Infinity;
  for (const e of [exp - 1, exp, exp + 1]) {
    for (const m of [1, 2, 5]) {
      const s = m * 10 ** e;
      const err = Math.abs(Math.log(s / unitsPerPx / targetPx));
      if (err < bestErr) {
        bestErr = err;
        best = s;
      }
    }
  }
  return best;
}

/** Tick label for a grid value, with as many decimals as the step needs. */
export function tickLabel(v: number, step: number): string {
  if (Math.abs(v) < step / 1e6) return '0';
  const a = Math.abs(v);
  if (a >= 1e6 || (a < 1e-4 && a > 0)) return v.toExponential(Math.max(0, -Math.floor(Math.log10(step)) + Math.floor(Math.log10(a)))).replace('e+', 'e');
  const dec = Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
  return v.toFixed(dec);
}
