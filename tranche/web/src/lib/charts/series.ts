/** Series colouring shared by every chart (brand.md §7). */
export type SeriesColor = number | 'pool' | null;

export interface Segment {
  key: string;
  label: string;
  /** Exact-enough fraction 0..1 for geometry. */
  frac: number;
  color: SeriesColor;
  /** Formatted value for labels / tooltips. */
  valueText: string;
  sub?: string;
}

export function fill(c: SeriesColor, patternId = 'hatch-pool'): string {
  if (c === 'pool') return `url(#${patternId})`;
  if (c === null || c > 7) return 'var(--color-text-subtle)';
  return `var(--color-viz-${c + 1})`;
}

export function cssFill(c: SeriesColor): string {
  if (c === 'pool') return '';
  if (c === null || c > 7) return 'background:var(--color-text-subtle)';
  return `background:var(--color-viz-${c + 1})`;
}

/** Nice round ticks for an axis (0 .. max). */
export function niceTicks(max: number, count = 5): number[] {
  if (max <= 0) return [0];
  const raw = max / count;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const norm = raw / mag;
  const step = (norm <= 1 ? 1 : norm <= 2 ? 2 : norm <= 2.5 ? 2.5 : norm <= 5 ? 5 : 10) * mag;
  const out: number[] = [];
  for (let v = 0; v <= max + step * 0.001; v += step) out.push(Number(v.toPrecision(12)));
  return out;
}
