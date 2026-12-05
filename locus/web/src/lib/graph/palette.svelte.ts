// Reads canvas colours from the design tokens (CSS variables) and tracks theme changes so the
// canvas redraws when the theme flips (data-theme attribute or the OS colour scheme).
class CanvasTheme {
  /** Bumped on every theme change; read it inside effects to redraw. */
  tick = $state(0);
  private started = false;

  start() {
    if (this.started || typeof window === 'undefined') return;
    this.started = true;
    const bump = () => (this.tick += 1);
    new MutationObserver(bump).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    window.matchMedia?.('(prefers-color-scheme: dark)').addEventListener('change', bump);
    void document.fonts?.ready.then(bump);
  }

  /** Effective theme (resolves "system"). */
  get dark(): boolean {
    void this.tick;
    const t = document.documentElement.dataset.theme;
    if (t === 'dark') return true;
    if (t === 'light') return false;
    return window.matchMedia?.('(prefers-color-scheme: dark)').matches ?? false;
  }
}
export const canvasTheme = new CanvasTheme();

export interface CanvasColors {
  canvas: string;
  gridMinor: string;
  gridMajor: string;
  axis: string;
  axisLabel: string;
  poi: string;
  poiHover: string;
  trace: string;
  fillOpacity: number;
  curves: string[];
  neutral: string;
}

export function readColors(): CanvasColors {
  const cs = getComputedStyle(document.documentElement);
  const v = (n: string) => cs.getPropertyValue(n).trim();
  return {
    canvas: v('--u-canvas') || 'Canvas',
    gridMinor: v('--u-grid-minor'),
    gridMajor: v('--u-grid-major'),
    axis: v('--u-axis'),
    axisLabel: v('--u-axis-label'),
    poi: v('--u-poi'),
    poiHover: v('--u-poi-hover'),
    trace: v('--u-trace'),
    fillOpacity: Number(v('--u-ineq-fill')) || 0.16,
    curves: [1, 2, 3, 4, 5, 6, 7, 8].map((i) => v(`--u-curve-${i}`)),
    neutral: v('--u-ink-3'),
  };
}

/** CSS colour for a palette slot (1-8), or neutral grey for slot null. */
export function slotVar(slot: number | null | undefined): string {
  return slot ? `var(--u-curve-${slot})` : 'var(--u-ink-3)';
}
