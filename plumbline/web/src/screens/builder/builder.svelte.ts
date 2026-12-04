import { SvelteMap } from 'svelte/reactivity';
import { api, isAbort, toApiError, unwrap, type Blueprint, type Domain, type Evaluation, type Form, type FormSummary, type ItemSummary } from '../../lib/api/client';
import { toast } from '../../lib/toast.svelte';
import { announce } from '../../lib/ui.svelte';

export interface Section {
  domain: Domain | null;
  ids: number[];
  /** Offset of the first row in the whole form (positions are offset + index + 1). */
  offset: number;
}
type Snapshot = { ids: number[]; cut: number };

/**
 * Form builder state. The client only arranges ids; every number shown comes from
 * POST /forms/evaluate (debounced, stale-request cancellation) and the form is autosaved with PATCH.
 */
export class BuilderState {
  blueprint = $state<Blueprint | null>(null);
  forms = $state<FormSummary[]>([]);
  form = $state<Form | null>(null);
  ids = $state<number[]>([]);
  cut = $state(0);
  items = new SvelteMap<number, ItemSummary>();
  reasons = new SvelteMap<number, string>();

  // bank
  bank = $state<ItemSummary[]>([]);
  bankTotal = $state(0);
  bankState = $state<'loading' | 'error' | 'ready'>('loading');
  q = $state('');
  domainFilter = $state<string | number>('');
  levelFilter = $state('');
  approvedOnly = $state(true);
  hideOverExposed = $state(true);

  // evaluation
  evaluation = $state<Evaluation | null>(null);
  evaluating = $state(false);
  evalError = $state(false);
  evaluatedAt = $state(0);
  evalMs = $state(0);

  // autosave
  saveState = $state<'saved' | 'pending' | 'saving' | 'error'>('saved');
  savedAt = $state(0);
  undoStack = $state<Snapshot[]>([]);

  locked = $derived(this.form?.status === 'published');
  length = $derived(this.form?.length ?? this.blueprint?.form_length ?? 0);
  idSet = $derived(new Set(this.ids));

  domains = $derived([...(this.blueprint?.domains ?? [])].sort((a, b) => a.position - b.position));

  sections = $derived.by((): Section[] => {
    const out: Section[] = [];
    let offset = 0;
    const known = new Set(this.domains.map((d) => d.id));
    for (const d of this.domains) {
      const ids = this.ids.filter((id) => this.items.get(id)?.domain_id === d.id);
      out.push({ domain: d, ids, offset });
      offset += ids.length;
    }
    const other = this.ids.filter((id) => !known.has(this.items.get(id)?.domain_id ?? -1));
    if (other.length) out.push({ domain: null, ids: other, offset });
    return out;
  });

  /** Presentational conflict map from ItemSummary.enemy_ids (evaluate stays authoritative). */
  enemyOf = $derived.by(() => {
    const m = new Map<number, number[]>();
    const onForm = this.idSet;
    for (const id of this.ids) {
      const it = this.items.get(id);
      if (!it) continue;
      for (const e of it.enemy_ids) {
        if (onForm.has(e)) m.set(id, [...(m.get(id) ?? []), e]);
      }
    }
    return m;
  });

  blockers = $derived((this.evaluation?.violations ?? []).filter((v) => v.severity === 'blocking'));

  private evalTimer: ReturnType<typeof setTimeout> | undefined;
  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  private evalCtl: AbortController | null = null;
  private evalSeq = 0;
  private saving = false;
  private saveAgain = false;
  private bankSeq = 0;

  code(id: number): string {
    return this.items.get(id)?.code ?? `#${id}`;
  }
  domainOf(id: number): Domain | undefined {
    const d = this.items.get(id)?.domain_id;
    return this.domains.find((x) => x.id === d);
  }

  // ---------- loading ----------
  setForm(f: Form) {
    this.form = f;
    for (const fi of f.items) this.items.set(fi.item.id, fi.item);
    this.ids = this.canonical([...f.items].sort((a, b) => a.position - b.position).map((fi) => fi.item.id));
    this.cut = f.cut_score;
    this.saveState = 'saved';
    this.savedAt = Date.parse(f.updated_at) || Date.now();
  }

  async loadBank() {
    const my = ++this.bankSeq;
    this.bankState = 'loading';
    try {
      const r = await unwrap(
        api.GET('/api/items', {
          params: {
            query: {
              q: this.q.trim() || undefined,
              domain_id: this.domainFilter === '' ? undefined : Number(this.domainFilter),
              level: (this.levelFilter || undefined) as 'recall' | 'application' | 'analysis' | undefined,
              status: this.approvedOnly ? 'approved' : undefined,
              hide_over_exposed: this.hideOverExposed,
              sort: '-r_pb',
              limit: 500,
            },
          },
        }),
      );
      if (my !== this.bankSeq) return;
      for (const it of r.items) if (!this.items.has(it.id) || !this.idSet.has(it.id)) this.items.set(it.id, it);
      this.bank = r.items;
      this.bankTotal = r.total;
      this.bankState = 'ready';
    } catch {
      if (my === this.bankSeq) this.bankState = 'error';
    }
  }

  // ---------- mutations ----------
  /** Keep rows grouped by blueprint domain order (stable within a domain). */
  canonical(ids: number[]): number[] {
    const order = new Map(this.domains.map((d, i) => [d.id, i]));
    const rank = (id: number) => order.get(this.items.get(id)?.domain_id ?? -1) ?? 999;
    return ids
      .map((id, i) => ({ id, i, r: rank(id) }))
      .sort((a, b) => a.r - b.r || a.i - b.i)
      .map((x) => x.id);
  }

  apply(next: number[], opts: { cut?: number; undo?: boolean } = {}) {
    if (this.locked) return;
    if (opts.undo !== false) this.undoStack = [...this.undoStack.slice(-49), { ids: this.ids, cut: this.cut }];
    this.ids = this.canonical(next);
    if (opts.cut !== undefined) this.cut = opts.cut;
    this.changed();
  }

  /** Why an add would be refused (presentational pre-check; evaluate/publish stay authoritative). */
  refusal(id: number): string | null {
    const it = this.items.get(id);
    if (!it) return 'Unknown item.';
    if (this.idSet.has(id)) return `${it.code} is already on this form.`;
    if (it.status !== 'approved') return `${it.code} is not approved. Only approved items can go on a form.`;
    if (it.over_exposed) return `${it.code} is over-exposed (seen in ${it.exposure} attempts). Choose another item.`;
    const enemies = this.enemiesOnForm(id);
    if (enemies.length) return `${it.code} is an enemy of ${enemies.map((e) => this.code(e)).join(', ')} on this form. Remove that item first.`;
    return null;
  }
  enemiesOnForm(id: number): number[] {
    const it = this.items.get(id);
    const out = new Set<number>();
    for (const e of it?.enemy_ids ?? []) if (this.idSet.has(e)) out.add(e);
    for (const f of this.ids) if (this.items.get(f)?.enemy_ids.includes(id)) out.add(f);
    return [...out];
  }

  /** Insert `id` into its own domain section at `index` (end when omitted). Returns false if refused. */
  add(id: number, index?: number, silent = false): boolean {
    if (this.locked) return false;
    const why = this.refusal(id);
    if (why) {
      if (!silent) {
        toast.warning(why);
        announce(why);
      }
      return false;
    }
    const it = this.items.get(id)!;
    const sec = this.sections.find((s) => s.domain?.id === it.domain_id);
    const secIds = sec ? [...sec.ids] : [];
    const at = index === undefined ? secIds.length : Math.max(0, Math.min(secIds.length, index));
    secIds.splice(at, 0, id);
    this.apply(this.replaceSection(it.domain_id, secIds));
    const name = sec?.domain?.name ?? 'its domain';
    announce(`Added ${it.code}. Position ${at + 1} of ${secIds.length} in ${name}.`);
    return true;
  }

  remove(id: number) {
    if (this.locked || !this.idSet.has(id)) return;
    this.apply(this.ids.filter((x) => x !== id));
    this.reasons.delete(id);
    announce(`Removed ${this.code(id)}.`);
  }

  /** Move within its domain section (`to` is the new index inside the section). */
  moveTo(id: number, to: number) {
    const it = this.items.get(id);
    if (!it || this.locked) return;
    const sec = this.sections.find((s) => s.domain?.id === it.domain_id);
    if (!sec) return;
    const list = sec.ids.filter((x) => x !== id);
    const at = Math.max(0, Math.min(list.length, to));
    list.splice(at, 0, id);
    if (list.join() === sec.ids.join()) return;
    this.apply(this.replaceSection(it.domain_id, list));
    announce(`Moved ${it.code}. Position ${at + 1} of ${list.length} in ${sec.domain?.name ?? 'section'}.`);
  }
  moveBy(id: number, delta: number) {
    const sec = this.sections.find((s) => s.ids.includes(id));
    if (!sec) return;
    this.moveTo(id, sec.ids.indexOf(id) + delta);
  }

  private replaceSection(domainId: number, secIds: number[]): number[] {
    const rest = this.ids.filter((x) => this.items.get(x)?.domain_id !== domainId);
    return [...rest, ...secIds];
  }

  setCut(v: number) {
    if (this.locked || v === this.cut) return;
    this.cut = v;
    this.changed();
  }

  undo() {
    const last = this.undoStack.at(-1);
    if (!last || this.locked) return;
    this.undoStack = this.undoStack.slice(0, -1);
    this.ids = last.ids;
    this.cut = last.cut;
    this.changed();
    toast.info('Undone.');
    announce('Last change undone.');
  }

  // ---------- server loop ----------
  changed() {
    this.saveState = 'pending';
    clearTimeout(this.evalTimer);
    this.evalTimer = setTimeout(() => void this.evaluate(), 150);
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => void this.save(), 800);
  }

  async evaluate() {
    if (!this.form) return;
    this.evalCtl?.abort();
    const ctl = new AbortController();
    this.evalCtl = ctl;
    const my = ++this.evalSeq;
    this.evaluating = true;
    const t0 = performance.now();
    try {
      const r = await unwrap(
        api.POST('/api/forms/evaluate', { body: { length: this.length, cut_score: this.cut, item_ids: this.ids }, signal: ctl.signal }),
      );
      if (my !== this.evalSeq) return; // a newer request owns the panel
      this.evaluation = r;
      this.evalError = false;
      this.evaluatedAt = Date.now();
      this.evalMs = performance.now() - t0;
      this.announceEval();
    } catch (e) {
      if (isAbort(e) || my !== this.evalSeq) return;
      this.evalError = true;
    } finally {
      if (my === this.evalSeq) this.evaluating = false;
    }
  }

  private announceTimer: ReturnType<typeof setTimeout> | undefined;
  private announceEval() {
    clearTimeout(this.announceTimer);
    this.announceTimer = setTimeout(() => {
      const e = this.evaluation;
      if (!e) return;
      const kr = e.projected_kr20.value;
      const pr = e.projected_pass_rate.value;
      const v = e.violations.length;
      announce(
        `${e.item_count} of ${e.length} items. Projected KR-20 ${kr === null ? 'not available' : kr.toFixed(2)}, pass rate ${pr === null ? 'not available' : Math.round(pr * 100) + '%'}. ${v} violation${v === 1 ? '' : 's'}.`,
      );
    }, 1000);
  }

  async save(): Promise<boolean> {
    if (!this.form || this.locked) return true;
    clearTimeout(this.saveTimer);
    if (this.saving) {
      this.saveAgain = true;
      return false;
    }
    this.saving = true;
    this.saveState = 'saving';
    const sentIds = this.ids;
    const sentCut = this.cut;
    try {
      const r = await unwrap(
        api.PATCH('/api/forms/{formId}', {
          params: { path: { formId: this.form.id } },
          body: { version: this.form.version, cut_score: sentCut, item_ids: sentIds },
        }),
      );
      this.form = { ...this.form, version: r.version, updated_at: r.updated_at, item_count: r.item_count, cut_score: r.cut_score };
      this.forms = this.forms.map((f) => (f.id === r.id ? { ...f, item_count: r.item_count, version: r.version, updated_at: r.updated_at } : f));
      const stillDirty = sentIds !== this.ids || sentCut !== this.cut;
      this.saveState = stillDirty ? 'pending' : 'saved';
      this.savedAt = Date.now();
      return true;
    } catch (e) {
      const err = toApiError(e);
      if (err.code === 'version-conflict' || err.code === 'form-published') {
        toast.warning(
          err.code === 'form-published' ? 'This form was published elsewhere and is now locked. Reloaded it.' : 'This form was saved elsewhere. Reloaded the latest draft; your last change was not kept.',
        );
        await this.reload();
      } else {
        this.saveState = 'error';
        toast.error(`Could not save the draft. ${err.status === 0 ? 'The server did not respond.' : err.message} Try again.`, {
          label: 'Retry',
          run: () => void this.save(),
        });
      }
      return false;
    } finally {
      this.saving = false;
      if (this.saveAgain) {
        this.saveAgain = false;
        void this.save();
      }
    }
  }

  async reload() {
    if (!this.form) return;
    try {
      const f = await unwrap(api.GET('/api/forms/{formId}', { params: { path: { formId: this.form.id } } }));
      this.setForm(f);
      this.undoStack = [];
      void this.evaluate();
    } catch {
      toast.error('Could not reload the form. Refresh the page.');
    }
  }

  async autofill() {
    if (!this.form || this.locked) return;
    try {
      const r = await unwrap(api.POST('/api/forms/assemble', { body: { length: this.length, item_ids: this.ids } }));
      const known = new Set(this.items.keys());
      const missing = r.item_ids.filter((id) => !known.has(id));
      if (missing.length) {
        // Picks outside the loaded bank page: fetch their summaries so rows can render.
        await Promise.all(
          missing.map((id) =>
            unwrap(api.GET('/api/items/{itemId}', { params: { path: { itemId: id } } }))
              .then((it) => this.items.set(id, it))
              .catch(() => {}),
          ),
        );
      }
      for (const p of r.picks) this.reasons.set(p.item_id, p.reason);
      const added = r.item_ids.filter((id) => !this.idSet.has(id)).length;
      this.apply(r.item_ids);
      if (added === 0) toast.info('Auto-fill found nothing to add. The form is full or no eligible items remain.');
      else toast.success(`Auto-fill added ${added} items. Press u to undo.`, { label: 'Undo', run: () => this.undo() });
      for (const u of r.unfilled) {
        const d = this.domains.find((x) => x.id === u.domain_id);
        toast.warning(`${d?.name ?? 'A domain'} is short by ${u.missing}. ${u.reason}`);
      }
    } catch (e) {
      const err = toApiError(e);
      toast.error(`Auto-fill failed. ${err.status === 0 ? 'The server did not respond.' : err.message} Try again.`);
    }
  }

  dispose() {
    clearTimeout(this.evalTimer);
    clearTimeout(this.announceTimer);
    this.evalCtl?.abort();
    if (this.saveState === 'pending') void this.save();
  }
}
