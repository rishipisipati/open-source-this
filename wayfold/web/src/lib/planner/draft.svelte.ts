// The browser-owned DRAFT layout of the open trip (ADR "State ownership"), shared by Planner and Discover.
// Every edit schedules POST /trips/{id}/evaluate (150 ms debounce, stale requests aborted); everything the UI
// shows about timing, legs, conflicts and satisfaction comes from that response. Nothing here computes them.
import { ApiError, reason } from '../api/client';
import { wf } from '../api/wayfold';
import type { Evaluation, Layout, PlaceBrief, SolveResult, StopInput } from '../api/types';

export const EVAL_DEBOUNCE_MS = 150;

export type EvalStatus = 'idle' | 'pending' | 'failed';
export interface Pos {
  day: number;
  index: number;
}

function clone(l: Layout): Layout {
  return { days: l.days.map((d) => ({ stops: d.stops.map((s) => ({ ...s })) })) };
}
function sized(l: Layout, days: number): Layout {
  const out = clone(l);
  while (out.days.length < days) out.days.push({ stops: [] });
  if (out.days.length > days) out.days.length = days;
  return out;
}

class Draft {
  tripId = $state<number | null>(null);
  baseVersion = $state(0);
  savedAt = $state<string | null>(null);
  layout = $state<Layout>({ days: [] });
  dirty = $state(false);
  loadState = $state<'idle' | 'loading' | 'ready' | 'error'>('idle');
  loadError = $state<string | null>(null);
  notFound = $state(false);

  evaluation = $state<Evaluation | null>(null);
  evalStatus = $state<EvalStatus>('idle');
  evalSlow = $state(false);
  evalSeq = $state(0);
  checkedAt = $state<number | null>(null);

  saving = $state(false);
  stale = $state(false);
  folding = $state(false);

  /** Briefs seen in responses (names/kinds/x,y for places not in the catalog yet). */
  briefs = $state<Record<number, PlaceBrief>>({});
  private undoStack: Layout[] = [];
  private timer: ReturnType<typeof setTimeout> | undefined;
  private slowTimer: ReturnType<typeof setTimeout> | undefined;
  private ctrl: AbortController | null = null;
  private days = 1;

  stopCount = $derived(this.layout.days.reduce((n, d) => n + d.stops.length, 0));

  /** Load the saved plan unless this trip's draft is already in memory. */
  async ensure(tripId: number, days: number): Promise<void> {
    this.days = days;
    if (this.tripId === tripId && this.loadState !== 'error') {
      if (this.loadState === 'ready' && this.layout.days.length !== days) this.resize(days);
      return;
    }
    await this.reload(tripId, days);
  }

  async reload(tripId = this.tripId, days = this.days): Promise<void> {
    if (tripId == null) return;
    this.cancelEval();
    if (this.tripId !== tripId) {
      this.evaluation = null;
      this.briefs = {};
    }
    this.tripId = tripId;
    this.days = days;
    this.loadState = 'loading';
    this.loadError = null;
    this.notFound = false;
    try {
      const p = await wf.plan(tripId);
      if (this.tripId !== tripId) return;
      this.baseVersion = p.version;
      this.savedAt = p.saved_at;
      this.layout = sized(p.layout, days);
      this.dirty = false;
      this.stale = false;
      this.undoStack = [];
      this.acceptEvaluation(p.evaluation);
      this.loadState = 'ready';
      // the saved evaluation is for the saved layout; re-check if we had to pad/trim days
      if (p.layout.days.length !== days) this.schedule();
    } catch (e) {
      if (this.tripId !== tripId) return;
      this.notFound = e instanceof ApiError && e.status === 404;
      this.loadError = reason(e);
      this.loadState = 'error';
    }
  }

  /** Trip settings changed the day count (Party): adjust the draft and re-check. */
  resize(days: number) {
    this.days = days;
    if (this.tripId == null || this.loadState !== 'ready' || this.layout.days.length === days) return;
    this.layout = sized(this.layout, days);
    this.schedule();
  }
  /** Trip rules changed elsewhere (budget, pace, party): re-check the draft. */
  invalidate() {
    if (this.tripId != null && this.loadState === 'ready') this.schedule();
  }

  private edit(next: Layout) {
    this.undoStack = [...this.undoStack.slice(-19), clone(this.layout)];
    this.layout = next;
    this.dirty = true;
    this.schedule();
  }

  get canUndo() {
    return this.undoStack.length > 0;
  }
  undo(): boolean {
    const prev = this.undoStack.pop();
    if (!prev) return false;
    this.layout = prev;
    this.dirty = true;
    this.schedule();
    return true;
  }

  find(placeId: number): Pos | null {
    for (let d = 0; d < this.layout.days.length; d++) {
      const i = this.layout.days[d]!.stops.findIndex((s) => s.place_id === placeId);
      if (i >= 0) return { day: d, index: i };
    }
    return null;
  }
  stopAt(p: Pos): StopInput | undefined {
    return this.layout.days[p.day]?.stops[p.index];
  }

  /** Move a stop; `to.index` is the insertion index in the target day after removal. */
  move(from: Pos, to: Pos): Pos | null {
    if (to.day < 0 || to.day >= this.layout.days.length) return null;
    const next = clone(this.layout);
    const [s] = next.days[from.day]!.stops.splice(from.index, 1);
    if (!s) return null;
    const target = next.days[to.day]!.stops;
    const idx = Math.max(0, Math.min(target.length, to.index));
    if (from.day === to.day && idx === from.index) return null;
    target.splice(idx, 0, s);
    this.edit(next);
    return { day: to.day, index: idx };
  }
  remove(p: Pos): StopInput | null {
    const next = clone(this.layout);
    const [s] = next.days[p.day]?.stops.splice(p.index, 1) ?? [];
    if (!s) return null;
    this.edit(next);
    return s;
  }
  /** Discover "Add to day N" (or move there when already planned). */
  add(placeId: number, day: number, brief?: PlaceBrief): Pos | null {
    if (brief) this.briefs = { ...this.briefs, [brief.id]: brief };
    const at = this.find(placeId);
    const target = this.layout.days[day];
    if (!target) return null;
    if (at) return at.day === day ? at : this.move(at, { day, index: target.stops.length });
    const next = clone(this.layout);
    next.days[day]!.stops.push({ place_id: placeId, pinned_start_min: null });
    this.edit(next);
    return { day, index: next.days[day]!.stops.length - 1 };
  }

  /** Fold: ask the solver for a new draft (not saved). */
  async fold(): Promise<SolveResult> {
    if (this.tripId == null) throw new Error('No trip open.');
    this.folding = true;
    try {
      const r = await wf.solve(this.tripId, 0);
      this.cancelEval();
      this.undoStack = [...this.undoStack.slice(-19), clone(this.layout)];
      this.layout = sized(r.layout, this.days);
      this.dirty = true;
      this.acceptEvaluation(r.evaluation);
      if (r.layout.days.length !== this.days) this.schedule();
      return r;
    } finally {
      this.folding = false;
    }
  }

  /** PUT /plan with the version the draft is based on. 409 sets `stale` (Reload / Save again). */
  async save(overwrite = false): Promise<boolean> {
    if (this.tripId == null || this.saving) return false;
    this.saving = true;
    try {
      let version = this.baseVersion;
      if (overwrite) version = (await wf.plan(this.tripId)).version;
      const p = await wf.savePlan(this.tripId, version, this.layout);
      this.baseVersion = p.version;
      this.savedAt = p.saved_at;
      this.dirty = false;
      this.stale = false;
      return true;
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        this.stale = true;
        return false;
      }
      throw e;
    } finally {
      this.saving = false;
    }
  }

  // ------------------------------------------------------------------ evaluation
  schedule() {
    clearTimeout(this.timer);
    this.ctrl?.abort();
    this.evalStatus = 'pending';
    this.timer = setTimeout(() => void this.runEval(), EVAL_DEBOUNCE_MS);
  }
  retry() {
    this.schedule();
  }
  private cancelEval() {
    clearTimeout(this.timer);
    clearTimeout(this.slowTimer);
    this.ctrl?.abort();
    this.ctrl = null;
    this.evalSlow = false;
    this.evalStatus = 'idle';
  }
  private async runEval() {
    const tripId = this.tripId;
    if (tripId == null) return;
    const ctrl = new AbortController();
    this.ctrl = ctrl;
    clearTimeout(this.slowTimer);
    this.evalSlow = false;
    this.slowTimer = setTimeout(() => (this.evalSlow = true), 1000);
    try {
      const ev = await wf.evaluate(tripId, $state.snapshot(this.layout), ctrl.signal);
      if (ctrl.signal.aborted || this.ctrl !== ctrl) return;
      this.acceptEvaluation(ev);
    } catch {
      if (ctrl.signal.aborted || this.ctrl !== ctrl) return;
      this.evalStatus = 'failed';
    } finally {
      if (this.ctrl === ctrl) {
        clearTimeout(this.slowTimer);
        this.evalSlow = false;
        this.ctrl = null;
      }
    }
  }
  private acceptEvaluation(ev: Evaluation) {
    const b = { ...this.briefs };
    for (const d of ev.days) for (const s of d.stops) b[s.place.id] = s.place;
    if (ev.stay) b[ev.stay.id] = ev.stay;
    this.briefs = b;
    this.evaluation = ev;
    this.evalStatus = 'idle';
    this.checkedAt = Date.now();
    this.evalSeq++;
  }
}

export const draft = new Draft();
