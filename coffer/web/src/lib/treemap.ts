/**
 * Squarified treemap layout (Bruls, Huizing, van Wijk 2000). Presentation only: the values are
 * API-provided file counts; nothing here evaluates access or reach.
 */
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

function worst(row: number[], side: number): number {
  let sum = 0;
  let max = -Infinity;
  let min = Infinity;
  for (const r of row) {
    sum += r;
    if (r > max) max = r;
    if (r < min) min = r;
  }
  const s2 = side * side;
  const sum2 = sum * sum;
  return Math.max((s2 * max) / sum2, sum2 / (s2 * min));
}

/** Lay out `values` (any order; output keeps input order) to fill `rect`. */
export function squarify(values: number[], rect: Rect): Rect[] {
  const total = values.reduce((a, b) => a + b, 0);
  const out: Rect[] = new Array<Rect>(values.length);
  if (total <= 0 || rect.w <= 0 || rect.h <= 0) {
    values.forEach((_, i) => (out[i] = { x: rect.x, y: rect.y, w: 0, h: 0 }));
    return out;
  }
  const scale = (rect.w * rect.h) / total;
  const order = values.map((v, i) => ({ a: v * scale, i })).sort((p, q) => q.a - p.a);
  let { x, y, w, h } = rect;
  let k = 0;
  while (k < order.length) {
    const side = Math.min(w, h);
    const row: typeof order = [];
    let areas: number[] = [];
    while (k < order.length) {
      const cand = [...areas, order[k]!.a];
      if (areas.length === 0 || worst(cand, side) <= worst(areas, side)) {
        row.push(order[k]!);
        areas = cand;
        k++;
      } else break;
    }
    const sum = areas.reduce((a, b) => a + b, 0);
    if (w >= h) {
      const cw = sum / h;
      let cy = y;
      for (const r of row) {
        const rh = r.a / cw;
        out[r.i] = { x, y: cy, w: cw, h: rh };
        cy += rh;
      }
      x += cw;
      w -= cw;
    } else {
      const ch = sum / w;
      let cx = x;
      for (const r of row) {
        const rw = r.a / ch;
        out[r.i] = { x: cx, y, w: rw, h: ch };
        cx += rw;
      }
      y += ch;
      h -= ch;
    }
  }
  return out;
}

export interface Placed<T> {
  rect: Rect;
  item: T | null; // null = the "N more" tile
  hidden: T[]; // items folded into the "N more" tile
}

/**
 * Squarify `items` by `value`, largest first; when tiles would fall below `minW` x `minH`, fold the
 * smallest into one "N more" tile. Each rect is inset by gap/2 so neighbours sit `gap` apart.
 */
export function layoutTiles<T>(items: T[], value: (t: T) => number, w: number, h: number, opts: { minW?: number; minH?: number; gap?: number } = {}): Placed<T>[] {
  const minW = opts.minW ?? 56;
  const minH = opts.minH ?? 40;
  const gap = opts.gap ?? 2;
  if (w <= 0 || h <= 0 || items.length === 0) return [];
  const sorted = [...items].sort((a, b) => value(b) - value(a));
  const total = sorted.reduce((s, t) => s + Math.max(0, value(t)), 0) || sorted.length;
  const minShare = ((minW + gap) * (minH + gap) * 1.6) / (w * h);
  const fits = (r: Rect) => r.w - gap >= minW && r.h - gap >= minH;

  for (let keep = sorted.length; keep >= 0; keep--) {
    const shown = sorted.slice(0, keep);
    const rest = sorted.slice(keep);
    const vals = shown.map((t) => Math.max(value(t), total * 0.0005));
    if (rest.length) {
      const restSum = rest.reduce((s, t) => s + Math.max(0, value(t)), 0);
      vals.push(Math.max(restSum, total * minShare));
    }
    const rects = squarify(vals, { x: 0, y: 0, w, h });
    if (rects.every(fits) || keep === 0) {
      const inset = (r: Rect): Rect => ({ x: r.x + gap / 2, y: r.y + gap / 2, w: Math.max(0, r.w - gap), h: Math.max(0, r.h - gap) });
      const placed: Placed<T>[] = shown.map((t, i) => ({ rect: inset(rects[i]!), item: t, hidden: [] }));
      if (rest.length) placed.push({ rect: inset(rects[rects.length - 1]!), item: null, hidden: rest });
      return placed;
    }
  }
  return [];
}

/** Nearest rect from `from` in an arrow direction (centre-to-centre, penalising off-axis distance). */
export function nearestInDirection(rects: Rect[], from: number, dir: 'left' | 'right' | 'up' | 'down'): number {
  const a = rects[from];
  if (!a) return from;
  const ax = a.x + a.w / 2;
  const ay = a.y + a.h / 2;
  let best = from;
  let bestScore = Infinity;
  rects.forEach((r, i) => {
    if (i === from) return;
    const bx = r.x + r.w / 2;
    const by = r.y + r.h / 2;
    const dx = bx - ax;
    const dy = by - ay;
    let along: number;
    let across: number;
    if (dir === 'right') [along, across] = [r.x - (a.x + a.w) >= -1 ? dx : -1, dy];
    else if (dir === 'left') [along, across] = [a.x - (r.x + r.w) >= -1 ? -dx : -1, dy];
    else if (dir === 'down') [along, across] = [r.y - (a.y + a.h) >= -1 ? dy : -1, dx];
    else [along, across] = [a.y - (r.y + r.h) >= -1 ? -dy : -1, dx];
    if (along <= 0) return;
    const score = along + Math.abs(across) * 2;
    if (score < bestScore) {
      bestScore = score;
      best = i;
    }
  });
  return best;
}
