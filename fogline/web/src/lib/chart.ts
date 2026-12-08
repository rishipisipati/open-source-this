// Pixel geometry helpers for hand-rolled SVG charts. No domain math here.

export function niceStep(raw: number): number {
  if (!isFinite(raw) || raw <= 0) return 1;
  const p = Math.pow(10, Math.floor(Math.log10(raw)));
  const f = raw / p;
  const m = f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10;
  return m * p;
}

/** Axis top and gridline values for a 0-based axis with about `n` lines. */
export function niceAxis(max: number, n = 3): { top: number; ticks: number[] } {
  const step = niceStep(Math.max(max, 1) / n);
  const top = Math.max(step, Math.ceil(max / step) * step);
  const ticks: number[] = [];
  for (let v = step; v <= top + 1e-9; v += step) ticks.push(v);
  return { top, ticks };
}

/** Time ticks every 5 min, widened so labels keep at least `minPx` apart. */
export function timeTicks(duration: number, pxPerSecond: number, minPx = 52): number[] {
  const steps = [300, 600, 900, 1200, 1800];
  const step = steps.find((s) => s * pxPerSecond >= minPx) ?? 1800;
  const out: number[] = [];
  for (let t = 0; t <= duration; t += step) out.push(t);
  return out;
}

export function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

/** Build an SVG path from points, skipping nulls (each null breaks the line). */
export function path(points: [number, number | null][]): string {
  let d = '';
  let pen = false;
  for (const [x, y] of points) {
    if (y === null || !isFinite(y)) {
      pen = false;
      continue;
    }
    d += (pen ? 'L' : 'M') + x.toFixed(1) + ',' + y.toFixed(1);
    pen = true;
  }
  return d;
}

/** Closed band polygons between two nullable series, split at nulls. */
export function bandPaths(xs: number[], lo: (number | null)[], hi: (number | null)[]): string[] {
  const out: string[] = [];
  let seg: number[] = [];
  const flush = () => {
    if (seg.length > 1) {
      const top = seg.map((i) => `${xs[i].toFixed(1)},${(hi[i] as number).toFixed(1)}`);
      const bot = seg
        .slice()
        .reverse()
        .map((i) => `${xs[i].toFixed(1)},${(lo[i] as number).toFixed(1)}`);
      out.push('M' + top.join('L') + 'L' + bot.join('L') + 'Z');
    }
    seg = [];
  };
  for (let i = 0; i < xs.length; i++) {
    if (lo[i] === null || hi[i] === null) flush();
    else seg.push(i);
  }
  flush();
  return out;
}
