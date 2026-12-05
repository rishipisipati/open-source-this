// Display formatting for numbers shown on the canvas and in popovers (view only).

/** Trim trailing zeros: fmt(2.50, 2) -> "2.5". Uses exponent notation for very large/small values. */
export function fmt(n: number, digits = 4): string {
  if (!Number.isFinite(n)) return '-';
  if (n === 0 || Object.is(n, -0)) return '0';
  const a = Math.abs(n);
  if (a >= 1e7 || a < 1e-4) return n.toExponential(Math.min(3, digits)).replace(/\.?0+e/, 'e').replace('e+', 'e');
  return n
    .toFixed(digits)
    .replace(/(\.\d*?)0+$/, '$1')
    .replace(/\.$/, '')
    .replace(/^-0$/, '0');
}

/** A residual or tolerance: "3.1e-13". */
export function sci(n: number): string {
  if (!Number.isFinite(n)) return '-';
  if (n === 0) return '0';
  return n.toExponential(1).replace('e+', 'e');
}

/** Decimals implied by a slider step: 0.1 -> 1, 0.25 -> 2, 1 -> 0. */
export function stepDecimals(step: number): number {
  if (!Number.isFinite(step) || step <= 0) return 2;
  const s = String(step);
  if (s.includes('e-')) return Number(s.split('e-')[1]);
  return s.includes('.') ? (s.split('.')[1] ?? '').length : 0;
}

/** Value snapped to the step grid anchored at `min`, printed with the step's decimals. */
export function snap(value: number, min: number, step: number): number {
  const d = stepDecimals(step);
  const k = Math.round((value - min) / step);
  return Number((min + k * step).toFixed(Math.min(12, d + 2)));
}

export function fmtStep(value: number, step: number): string {
  const d = Math.min(10, stepDecimals(step));
  return fmt(Number(value.toFixed(d)), d);
}

/** Minus sign for display in prose. */
export const coord = (x: number, y: number, digits = 2) => `(${fmt(x, digits)}, ${fmt(y, digits)})`;
