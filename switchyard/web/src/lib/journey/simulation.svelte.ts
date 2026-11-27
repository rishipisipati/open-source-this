// Live dry-run: POST /journeys/{id}/simulate with the DRAFT graph, debounced 150 ms.
// A newer request aborts the stale one, so counts never arrive out of order.
import { api, unwrap, reason } from '../api/client';
import type { SimulateRequest, SimulationResult, Trace } from '../api/types';
import type { DraftGraph } from './graph';
import { toApi } from './graph';

export type Source = { kind: 'real' } | { kind: 'simulator'; profiles: number; seed: number };

export class Simulation {
  result = $state<SimulationResult | null>(null);
  error = $state<string | null>(null);
  running = $state(false);
  /** The graph changed after the last result arrived. */
  stale = $state(false);
  updatedAt = $state<number | null>(null);
  trace = $state<Trace | null>(null);
  traceLoading = $state(false);
  traceError = $state<string | null>(null);

  private timer: ReturnType<typeof setTimeout> | undefined;
  private ctrl: AbortController | null = null;
  private seq = 0;

  constructor(private journeyId: () => number) {}

  /** Schedule a run (debounced). */
  request(graph: DraftGraph, source: Source, delay = 150): void {
    this.stale = true;
    clearTimeout(this.timer);
    const body: SimulateRequest = { graph: toApi(structuredClone($state.snapshot(graph) as DraftGraph)), source };
    this.timer = setTimeout(() => void this.run(body), delay);
  }

  private async post(body: SimulateRequest, signal: AbortSignal): Promise<SimulationResult> {
    return unwrap(api.POST('/api/journeys/{id}/simulate', { params: { path: { id: this.journeyId() } }, body, signal }));
  }

  private async run(body: SimulateRequest): Promise<void> {
    this.ctrl?.abort();
    const ctrl = new AbortController();
    this.ctrl = ctrl;
    const my = ++this.seq;
    this.running = true;
    try {
      const r = await this.post(body, ctrl.signal);
      if (my !== this.seq) return;
      this.result = r;
      this.error = null;
      this.stale = false;
      this.updatedAt = Date.now();
    } catch (e) {
      if (ctrl.signal.aborted || my !== this.seq) return;
      this.error = reason(e);
    } finally {
      if (my === this.seq) this.running = false;
    }
  }

  /** One profile's simulated trace (same request plus trace_profile_id). */
  async loadTrace(graph: DraftGraph, source: Source, profileId: number): Promise<void> {
    this.traceLoading = true;
    this.traceError = null;
    this.trace = null;
    try {
      const body: SimulateRequest = { graph: toApi($state.snapshot(graph) as DraftGraph), source, trace_profile_id: profileId };
      const r = await this.post(body, new AbortController().signal);
      this.trace = r.trace;
    } catch (e) {
      this.traceError = reason(e);
    } finally {
      this.traceLoading = false;
    }
  }

  dispose(): void {
    clearTimeout(this.timer);
    this.ctrl?.abort();
  }
}
