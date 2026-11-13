/**
 * Explain panel state (F13). Client-engine numbers carry a live `build` closure (re-evaluated as
 * sliders move); server numbers are fetched from `GET /explain?id=`. The id lives in `#explain=`.
 */
import { api, unwrap, ApiError } from '../api/client';
import { router } from '../router.svelte';
import { session } from './session.svelte';
import type { ExplainStep, ExplainTrace } from '../engine/types';

export interface ExplainMeta {
  engine?: string;
  computeMs?: number;
}

type Builder = () => ExplainTrace | null;
type Resolver = (id: string) => Builder | null;

class Explain {
  isOpen = $state(false);
  activeId = $state<string | null>(null);
  loading = $state(false);
  error = $state<ApiError | null>(null);
  serverTrace = $state<ExplainTrace | null>(null);
  builder = $state<Builder | null>(null);
  stack = $state<{ id: string; builder: Builder | null; server: ExplainTrace | null }[]>([]);
  meta = $state<ExplainMeta>({});
  /** Bumps on open/retarget to replay the trace pulse. */
  pulse = $state(0);
  origin: HTMLElement | null = null;
  private resolvers = new Set<Resolver>();

  trace: ExplainTrace | null = $derived(this.builder ? this.builder() : this.serverTrace);

  /** Scenario-input pointers (e.g. `/preMoney`) that feed the open derivation. */
  tracedFields: Set<string> = $derived.by(() => {
    const out = new Set<string>();
    const t = this.trace;
    if (!t) return out;
    const visit = (inputs: ExplainTrace['inputs']) => {
      for (const i of inputs) if (i.source?.field) out.add(i.source.field);
    };
    visit(t.inputs);
    for (const s of t.steps) visit(s.inputs);
    return out;
  });

  /** Pages register a resolver so `#explain=` deep links to client numbers survive reload. */
  register(r: Resolver): () => void {
    this.resolvers.add(r);
    return () => this.resolvers.delete(r);
  }

  isActive(id: string | null | undefined): boolean {
    return !!id && this.isOpen && this.activeId === id;
  }

  showLocal(id: string, builder: Builder, origin?: HTMLElement | null, meta: ExplainMeta = {}): void {
    if (origin !== undefined) this.origin = origin;
    this.activeId = id;
    this.builder = builder;
    this.serverTrace = null;
    this.error = null;
    this.loading = false;
    this.meta = meta;
    this.stack = [];
    this.isOpen = true;
    this.pulse++;
    router.setHash(`explain=${encodeURIComponent(id)}`);
  }

  async showServer(id: string, origin?: HTMLElement | null): Promise<void> {
    if (origin !== undefined) this.origin = origin;
    this.activeId = id;
    this.builder = null;
    this.stack = [];
    this.isOpen = true;
    this.pulse++;
    router.setHash(`explain=${encodeURIComponent(id)}`);
    await this.fetch(id);
  }

  private async fetch(id: string): Promise<void> {
    const cid = session.company?.id;
    if (!cid) return;
    this.loading = true;
    this.error = null;
    const t0 = performance.now();
    try {
      const tr = await unwrap(api.GET('/companies/{companyId}/explain', { params: { path: { companyId: cid }, query: { id } } }));
      if (this.activeId !== id) return;
      this.serverTrace = tr;
      this.meta = { engine: 'server', computeMs: Math.round(performance.now() - t0) };
    } catch (e) {
      if (this.activeId !== id) return;
      this.error = e instanceof ApiError ? e : new ApiError(0, null, null);
      this.serverTrace = null;
    } finally {
      if (this.activeId === id) this.loading = false;
    }
  }

  retry(): void {
    if (this.activeId && !this.builder) void this.fetch(this.activeId);
  }

  /** Open by id: local resolvers first, then the server. */
  openById(id: string): void {
    for (const r of this.resolvers) {
      const b = r(id);
      if (b) {
        this.showLocal(id, b);
        return;
      }
    }
    void this.showServer(id);
  }

  /** Drill into a step that fed this one (breadcrumb stack). Returns false if not available. */
  drill(stepRef: string): boolean {
    const cur = this.trace;
    if (!cur || !this.activeId) return false;
    const pool = (cur as ExplainTrace & { __pool?: ExplainStep[] }).__pool;
    if (!pool || !pool.some((s) => s.id === stepRef)) return false;
    this.stack = [...this.stack, { id: this.activeId, builder: this.builder, server: this.serverTrace }];
    const parent = this.builder;
    const id = this.activeId.replace(/:[^:]+$/, `:${stepRef}`);
    this.activeId = id;
    this.builder = () => {
      const t = parent?.() ?? cur;
      const p = (t as ExplainTrace & { __pool?: ExplainStep[] }).__pool ?? pool;
      return traceFromSteps(p, stepRef, { context: t.context });
    };
    this.serverTrace = null;
    return true;
  }

  back(): void {
    const prev = this.stack[this.stack.length - 1];
    if (!prev) return;
    this.stack = this.stack.slice(0, -1);
    this.activeId = prev.id;
    this.builder = prev.builder;
    this.serverTrace = prev.server;
  }

  close(): void {
    this.isOpen = false;
    this.activeId = null;
    this.builder = null;
    this.serverTrace = null;
    this.stack = [];
    router.setHash(null);
    const o = this.origin;
    this.origin = null;
    if (o && document.contains(o)) queueMicrotask(() => o.focus());
  }
}

export const explain = new Explain();

/**
 * Assemble a trace for `targetId` from a flat step list: the target plus every step it depends
 * on (via `stepRef`), in dependency order. The full list rides along for drill-down.
 */
export function traceFromSteps(
  all: ExplainStep[],
  targetId: string,
  meta: { title?: string; context?: string; conventions?: string[]; explainId?: string } = {},
): ExplainTrace {
  const byId = new Map(all.map((s) => [s.id, s]));
  const target = byId.get(targetId);
  const order: ExplainStep[] = [];
  const seen = new Set<string>();
  const visit = (id: string, depth: number) => {
    if (seen.has(id) || depth > 12) return;
    const s = byId.get(id);
    if (!s) return;
    seen.add(id);
    for (const i of s.inputs) if (i.stepRef) visit(i.stepRef, depth + 1);
    order.push(s);
  };
  visit(targetId, 0);
  const steps = order.length > 7 ? order.slice(-7) : order;
  const trace: ExplainTrace & { __pool?: ExplainStep[] } = {
    explainId: meta.explainId ?? targetId,
    title: meta.title ?? target?.label ?? targetId,
    context: meta.context ?? '',
    result: { value: target?.value ?? '', unit: target?.unit ?? 'shares' },
    formula: target?.formula ?? '',
    steps,
    inputs: target?.inputs ?? [],
    conventions: meta.conventions ?? [
      'Shares round down to whole shares; the pool top-up rounds up.',
      'Price per share is carried exactly, issued at 6 dp (half-up), shown at 4 dp.',
      'Ratios are exact fractions rounded half-up to 10 dp.',
    ],
    sources: [],
    stale: false,
  };
  Object.defineProperty(trace, '__pool', { value: all, enumerable: false });
  return trace;
}
