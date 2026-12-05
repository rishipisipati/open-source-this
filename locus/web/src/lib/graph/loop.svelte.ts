// Closed-loop request scheduler for the engine: debounced, never overlapping, latest state wins.
// - request(): replaces the pending request; it is sent after `debounce` ms (or at once with immediate).
// - At most one request is in flight. A newer request waits for it, then goes out.
// - 429 / 503 keep the last good result and retry after Retry-After.
import { ApiError, reason } from '../api/client';

export type LoopStatus = 'idle' | 'error' | 'rate-limited' | 'busy';

export class EvalLoop<Req, Res> {
  result = $state.raw<Res | null>(null);
  status = $state<LoopStatus>('idle');
  inflight = $state(false);
  error = $state<string | null>(null);
  /** Requests sent so far (handy for tests and diagnostics). */
  sent = $state(0);

  private pending: { req: Req; key: string } | null = null;
  private lastKey = '';
  private inflightKey = '';
  private failed: Req | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private retryUntil = 0;
  private disposed = false;

  constructor(
    private run: (req: Req) => Promise<Res>,
    private opts: { debounce?: number; onResult?: (res: Res, req: Req) => void } = {},
  ) {}

  request(req: Req, immediate = false) {
    const key = JSON.stringify(req);
    if (!this.pending && (key === this.inflightKey || (key === this.lastKey && !this.inflight && this.status === 'idle'))) return;
    this.pending = { req, key };
    clearTimeout(this.timer);
    this.timer = undefined;
    if (immediate) this.pump();
    else this.timer = setTimeout(() => {
      this.timer = undefined;
      this.pump();
    }, this.opts.debounce ?? 150);
  }

  retry() {
    if (this.failed) this.request(this.failed, true);
  }

  /** Forget the dedupe key so the next identical request is sent again. */
  invalidate() {
    this.lastKey = '';
  }

  dispose() {
    this.disposed = true;
    clearTimeout(this.timer);
  }

  private async pump() {
    if (this.disposed || this.inflight || !this.pending) return;
    const wait = this.retryUntil - Date.now();
    if (wait > 0) {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => {
        this.timer = undefined;
        this.pump();
      }, wait);
      return;
    }
    const { req, key } = this.pending;
    this.pending = null;
    this.inflight = true;
    this.inflightKey = key;
    this.sent += 1;
    try {
      const res = await this.run(req);
      if (this.disposed) return;
      this.result = res;
      this.lastKey = key;
      this.status = 'idle';
      this.error = null;
      this.failed = null;
      this.opts.onResult?.(res, req);
    } catch (e) {
      if (this.disposed) return;
      this.failed = req;
      if (e instanceof ApiError && (e.status === 429 || e.status === 503)) {
        this.status = e.status === 429 ? 'rate-limited' : 'busy';
        this.retryUntil = Date.now() + (e.retryAfter ?? (e.status === 429 ? 2 : 1)) * 1000;
        // keep the latest wish: retry this one unless something newer is already queued
        if (!this.pending) this.pending = { req, key };
      } else {
        this.status = 'error';
        this.error = reason(e);
      }
    } finally {
      this.inflight = false;
      this.inflightKey = '';
      // A newer request queued while we were busy: send it now unless its debounce is still running.
      if (this.pending && !this.timer && !this.disposed) void this.pump();
    }
  }
}
