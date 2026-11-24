import { api, unwrap } from '../../lib/api/client';
import type { EvaluateRequest, Evaluation } from '../../lib/api/types';

/**
 * Live placement check. `request` debounces (150 ms) during drag; `now` fires immediately
 * (final evaluation on drop). Stale responses are discarded by sequence number.
 */
export class Evaluator {
  result = $state<Evaluation | null>(null);
  pending = $state(false);
  failed = $state(false);
  /** key of the request the current `result` answers */
  resultKey = $state('');
  evaluatedAt = $state(0);
  private seq = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private ctrl: AbortController | null = null;
  private lastKey = '';

  constructor(private delay = 150) {}

  request(req: EvaluateRequest) {
    const key = keyOf(req);
    if (key === this.lastKey) return;
    this.lastKey = key;
    this.pending = true;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.run(req, key), this.delay);
  }

  async now(req: EvaluateRequest): Promise<Evaluation | null> {
    clearTimeout(this.timer);
    const key = keyOf(req);
    if (key === this.resultKey && this.result && !this.pending) return this.result;
    this.lastKey = key;
    return this.run(req, key);
  }

  private async run(req: EvaluateRequest, key: string): Promise<Evaluation | null> {
    const my = ++this.seq;
    this.ctrl?.abort();
    const ctrl = new AbortController();
    this.ctrl = ctrl;
    this.pending = true;
    try {
      const r = await unwrap(api.POST('/api/plan/evaluate', { body: req, signal: ctrl.signal }));
      if (my !== this.seq) return r;
      this.result = r;
      this.resultKey = key;
      this.failed = false;
      this.evaluatedAt = Date.now();
      return r;
    } catch {
      if (my === this.seq && !ctrl.signal.aborted) {
        this.failed = true;
        this.resultKey = key;
      }
      return null;
    } finally {
      if (my === this.seq) this.pending = false;
    }
  }

  reset() {
    clearTimeout(this.timer);
    this.ctrl?.abort();
    this.seq++;
    this.result = null;
    this.pending = false;
    this.failed = false;
    this.lastKey = '';
    this.resultKey = '';
  }
}

function keyOf(r: EvaluateRequest) {
  return `${r.load_id}|${r.truck_id}|${r.start_at}`;
}
