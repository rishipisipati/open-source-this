// Simulator feed: fetches 10 Hz position windows from the API, prefetches ahead of the playhead and
// linearly interpolates between frames PURELY FOR DRAWING. The simulation itself lives in the API.
import { api, unwrap } from './api/client';
import type { SimFrames } from './api/types';

export const WINDOW_MS = 30_000;
export const ENTITIES = 23;

export interface Pose {
  /** x,y in cm per entity (NaN when unknown). */
  xy: Float32Array;
  carrier: number;
}

export class SimFeed {
  private cache = new Map<number, SimFrames>();
  private inflight = new Map<number, Promise<void>>();
  error = false;
  constructor(private matchId: number, private durationMs: number | null) {}

  private win(t: number) {
    return Math.floor(Math.max(0, t) / WINDOW_MS);
  }
  private fetchWin(w: number): Promise<void> {
    if (this.cache.has(w)) return Promise.resolve();
    const from = w * WINDOW_MS;
    if (this.durationMs != null && from >= this.durationMs) return Promise.resolve();
    let p = this.inflight.get(w);
    if (!p) {
      // span + 100 ms so interpolation across the window boundary has its next frame
      p = unwrap(api.GET('/api/matches/{matchId}/sim/frames', { params: { path: { matchId: this.matchId }, query: { from_ms: from, span_ms: WINDOW_MS + 100 } } }))
        .then((f) => {
          this.cache.set(w, f);
          this.error = false;
          if (this.cache.size > 8) {
            const far = [...this.cache.keys()].sort((a, b) => Math.abs(b - w) - Math.abs(a - w))[0];
            if (far != null) this.cache.delete(far);
          }
        })
        .catch(() => {
          this.error = true;
        })
        .finally(() => this.inflight.delete(w));
      this.inflight.set(w, p);
    }
    return p;
  }
  /** Ensure the window under `t` is loaded and prefetch the neighbour in the direction of travel. */
  ensure(t: number, dir: number = 1): Promise<void> {
    const w = this.win(t);
    const p = this.fetchWin(w);
    const into = t - w * WINDOW_MS;
    if (dir >= 0 && into > WINDOW_MS * 0.5) void this.fetchWin(w + 1);
    if (dir < 0 && into < WINDOW_MS * 0.5 && w > 0) void this.fetchWin(w - 1);
    return p;
  }
  ready(t: number): boolean {
    return this.cache.has(this.win(t));
  }
  /** Interpolated pose at t (display only), or null while the window loads. */
  pose(t: number, out?: Pose): Pose | null {
    const f = this.cache.get(this.win(t));
    if (!f || f.frame_count < 1) return null;
    const step = 1000 / f.hz;
    const ec = f.entity_count;
    const pos = (t - f.t0_ms) / step;
    const i0 = Math.max(0, Math.min(f.frame_count - 1, Math.floor(pos)));
    const i1 = Math.min(f.frame_count - 1, i0 + 1);
    const a = Math.max(0, Math.min(1, pos - i0));
    const res = out ?? { xy: new Float32Array(ENTITIES * 2), carrier: -1 };
    const P = f.positions_cm;
    for (let e = 0; e < ENTITIES; e++) {
      for (let c = 0; c < 2; c++) {
        const v0 = P[(i0 * ec + e) * 2 + c];
        const v1 = P[(i1 * ec + e) * 2 + c];
        res.xy[e * 2 + c] = v0 == null ? NaN : v1 == null ? v0 : v0 + (v1 - v0) * a;
      }
    }
    res.carrier = f.possession[a < 0.5 ? i0 : i1] ?? -1;
    return res;
  }
}
