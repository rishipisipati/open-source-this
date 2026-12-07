// Live policy simulation. All scoring happens server-side (POST policy/preview); this class only
// debounces input (150 ms), aborts stale requests and keeps the last result on screen.
import { api, unwrap, isAbort, type S } from '../api/client';

export type Win = 7 | 14 | 30 | 90;
export const WINDOWS: Win[] = [7, 14, 30, 90];
export const asWin = (v: unknown, d: Win = 30): Win =>
  WINDOWS.includes(Number(v) as Win) ? (Number(v) as Win) : d;

export class PolicySim {
  /** Whole percent, 1..50. */
  flip = $state(10);
  pairs = $state(2);
  win = $state<Win>(30);
  saved = $state<S['Policy'] | null>(null);
  result = $state<S['PolicyPreview'] | null>(null);
  pending = $state(false);
  error = $state<unknown>(null);
  ready = $state(false);

  private ctrl: AbortController | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly slug: () => string;

  constructor(slug: () => string) {
    this.slug = slug;
  }

  get draft(): S['PolicyDraft'] {
    return { min_flip_rate: this.flip / 100, min_evidence_pairs: this.pairs, window_days: this.win };
  }

  /** Load the saved policy (or server defaults); URL overrides win when given. */
  async init(override: { flip?: number; pairs?: number; win?: Win } = {}): Promise<void> {
    try {
      const p = await unwrap(
        api.GET('/api/v1/projects/{p}/policy', { params: { path: { p: this.slug() } } }),
      );
      this.saved = p;
      this.flip = clamp(Math.round(p.min_flip_rate * 100), 1, 50);
      this.pairs = clamp(p.min_evidence_pairs, 1, 10);
      this.win = asWin(p.window_days);
    } catch {
      /* defaults stay; preview still runs */
    }
    if (override.flip != null) this.flip = clamp(override.flip, 1, 50);
    if (override.pairs != null) this.pairs = clamp(override.pairs, 1, 10);
    if (override.win != null) this.win = override.win;
    this.ready = true;
  }

  reset(): void {
    if (this.saved) {
      this.flip = clamp(Math.round(this.saved.min_flip_rate * 100), 1, 50);
      this.pairs = clamp(this.saved.min_evidence_pairs, 1, 10);
      this.win = asWin(this.saved.window_days);
    } else {
      this.flip = 10;
      this.pairs = 2;
      this.win = 30;
    }
  }

  schedule(delay = 150): void {
    clearTimeout(this.timer);
    this.pending = true;
    this.timer = setTimeout(() => void this.run(), delay);
  }

  async run(): Promise<void> {
    this.ctrl?.abort();
    const ctrl = new AbortController();
    this.ctrl = ctrl;
    this.pending = true;
    try {
      const r = await unwrap(
        api.POST('/api/v1/projects/{p}/policy/preview', {
          params: { path: { p: this.slug() } },
          body: this.draft,
          signal: ctrl.signal,
        }),
      );
      if (this.ctrl !== ctrl) return;
      this.result = r;
      this.error = null;
    } catch (e) {
      if (isAbort(e) || this.ctrl !== ctrl) return;
      this.error = e;
    } finally {
      if (this.ctrl === ctrl) this.pending = false;
    }
  }

  dispose(): void {
    clearTimeout(this.timer);
    this.ctrl?.abort();
  }
}

function clamp(n: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, n));
}
