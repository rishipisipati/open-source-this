import { api, unwrap, ApiError, type S } from '../../lib/api/client';
import { refs } from '../../lib/stores/refs.svelte';
import { toasts } from '../../lib/stores/toast.svelte';
import { chrome } from '../../lib/stores/chrome.svelte';
import { debounce, uuid, relTime } from '../../lib/util';
import type { ComboItem } from '../../lib/ui/Combobox.svelte';

type Rule = S['Rule'];
type Action = S['Action'];

export type SaveState = 'idle' | 'pending' | 'saving' | 'saved' | 'error' | 'conflict';

export interface SimCtx {
  user: (ComboItem & { country?: string }) | null;
  app_id: string;
  zone_id: string;
  country: string;
  platform: S['Platform'];
  risk: S['Risk'];
}

/** Strip fields the grammar does not allow for the action type. */
export function cleanAction(a: Action): Action {
  if (a.type !== 'mfa') return { type: a.type };
  const freq = a.frequency ?? 'every_signin';
  return freq === 'hours'
    ? { type: 'mfa', factor: a.factor ?? 'any', frequency: 'hours', hours: Math.min(720, Math.max(1, Number(a.hours) || 1)) }
    : { type: 'mfa', factor: a.factor ?? 'any', frequency: 'every_signin' };
}

function snap<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}

/**
 * Policy Studio state. All decisions (simulate, impact) come from the API; this class only
 * holds unsaved edits, autosaves the draft, and discards stale responses by request id.
 */
export class Studio {
  id: string;
  policy = $state<S['Policy'] | null>(null);
  loadError = $state<string | null>(null);
  loading = $state(true);

  rules = $state<Rule[]>([]);
  defaultAction = $state<Action>({ type: 'deny' });
  revision = 0;
  changes = $state<S['Change'][]>([]);
  hasChanges = $state(false);
  saveState = $state<SaveState>('idle');
  savedAt = $state<number | null>(null);
  now = $state(Date.now());
  private undoStack: { rules: Rule[]; defaultAction: Action }[] = [];
  private dirty = false;
  private saving: Promise<boolean> | null = null;

  sim = $state<S['SimulateResponse'] | null>(null);
  simLoading = $state(false);
  simError = $state<string | null>(null);
  simCtx = $state<SimCtx>({ user: null, app_id: '', zone_id: '', country: 'US', platform: 'windows', risk: 'low' });

  impact = $state<S['ImpactResponse'] | null>(null);
  impactLoading = $state(false);
  impactError = $state<string | null>(null);
  expanded = $state<string[]>([]);
  useSimCtx = $state(false);
  onlyChanged = $state(false);
  lastEvalMs = $state<number | null>(null);

  private simSeq = 0;
  private impSeq = 0;

  constructor(id: string) {
    this.id = id;
  }

  get publishedVersion() {
    return this.policy?.published.version ?? 0;
  }

  changeFor(ruleId: string): S['Change']['kind'][] {
    return this.changes.filter((c) => c.rule_id === ruleId).map((c) => c.kind);
  }

  async load() {
    this.loading = true;
    this.loadError = null;
    try {
      const [p] = await Promise.all([
        unwrap(api.GET('/api/v1/policies/{policyId}', { params: { path: { policyId: this.id } } })),
        refs.loadZones().catch(() => {}),
        refs.loadGroups().catch(() => {}),
        refs.loadApps().catch(() => {}),
      ]);
      this.policy = p;
      chrome.crumb = p.name;
      this.applyDraft(p.draft);
      this.undoStack = [];
      await this.initSimCtx();
      this.evaluate();
    } catch (e) {
      this.loadError = e instanceof ApiError && e.status === 404 ? 'This policy no longer exists.' : "Couldn't load this policy. Try again.";
    } finally {
      this.loading = false;
    }
  }

  private applyDraft(d: S['Draft']) {
    this.rules = snap(d.rules);
    this.defaultAction = snap(d.default_action);
    this.revision = d.revision;
    this.changes = d.changes;
    this.hasChanges = d.has_changes;
    if (this.policy) this.policy.draft = d;
    this.savedAt = d.updated_at ? new Date(d.updated_at).getTime() : null;
    this.saveState = 'saved';
    this.updateChrome();
  }

  private async initSimCtx() {
    if (this.simCtx.user && this.simCtx.app_id) return;
    const z = refs.defaultZone;
    const appId = this.policy?.apps[0]?.id ?? refs.apps[0]?.id ?? '';
    let user: SimCtx['user'] = null;
    try {
      // Prefer someone the app is actually assigned to, so the first trace shows rule steps.
      const groupId = refs.apps.find((a) => a.id === appId)?.group_ids?.[0];
      const query = groupId ? { limit: 1, status: 'active' as const, group_id: groupId } : { limit: 1, status: 'active' as const };
      const page = await unwrap(api.GET('/api/v1/users', { params: { query } }));
      const u = page.items[0];
      if (u) user = { id: u.id, label: u.display_name, secondary: u.email, country: u.country };
    } catch {
      /* simulator shows its own empty state */
    }
    this.simCtx = { user, app_id: appId, zone_id: z?.id ?? '', country: user?.country ?? 'US', platform: 'windows', risk: 'low' };
  }

  updateChrome() {
    const s = this.saveState;
    chrome.draft =
      s === 'saving' ? 'Saving draft…' : s === 'pending' ? 'Unsaved changes' : s === 'error' ? "Draft couldn't be saved" : this.savedAt ? `Draft saved ${relTime(new Date(this.savedAt).toISOString())}` : 'Draft';
  }

  get saveText() {
    void this.now;
    switch (this.saveState) {
      case 'saving':
        return 'Saving…';
      case 'pending':
        return 'Unsaved changes';
      case 'error':
        return "Couldn't save draft";
      case 'conflict':
        return 'Reloaded latest draft';
      default:
        if (!this.savedAt) return 'No edits yet';
        return Date.now() - this.savedAt < 60_000 ? 'Saved just now' : `Saved ${relTime(new Date(this.savedAt).toISOString())}`;
    }
  }

  // ---- edits -------------------------------------------------------------
  edit(mutate: (rules: Rule[]) => Rule[] | void, opts: { defaultAction?: Action } = {}) {
    this.undoStack.push({ rules: snap(this.rules), defaultAction: snap(this.defaultAction) });
    if (this.undoStack.length > 100) this.undoStack.shift();
    const copy = snap(this.rules);
    const next = mutate(copy) ?? copy;
    this.rules = next;
    if (opts.defaultAction) this.defaultAction = cleanAction(opts.defaultAction);
    this.touched();
  }

  undo() {
    const prev = this.undoStack.pop();
    if (!prev) {
      toasts.info('Nothing to undo.');
      return false;
    }
    this.rules = prev.rules;
    this.defaultAction = prev.defaultAction;
    this.touched();
    return true;
  }

  private touched() {
    this.dirty = true;
    this.saveState = 'pending';
    this.updateChrome();
    this.scheduleSave();
    this.scheduleEval();
  }

  move(from: number, to: number) {
    if (to < 0 || to >= this.rules.length || from === to) return false;
    this.edit((r) => {
      const [x] = r.splice(from, 1);
      r.splice(to, 0, x!);
    });
    return true;
  }

  newRule(): Rule {
    return { id: uuid(), name: 'New rule', enabled: true, conditions: [], action: { type: 'deny' } };
  }

  // ---- autosave ---------------------------------------------------------
  scheduleSave = debounce(() => void this.flush(), 600);

  /** Save pending edits now. Resolves true when the server has the latest local state. */
  async flush(): Promise<boolean> {
    this.scheduleSave.cancel();
    if (this.saving) {
      await this.saving;
    }
    if (!this.dirty) return this.saveState === 'saved';
    this.saving = this.doSave();
    const ok = await this.saving;
    this.saving = null;
    if (this.dirty && ok) return this.flush();
    return ok;
  }

  private async doSave(): Promise<boolean> {
    this.dirty = false;
    this.saveState = 'saving';
    this.updateChrome();
    try {
      const d = await unwrap(
        api.PUT('/api/v1/policies/{policyId}/draft', {
          params: { path: { policyId: this.id } },
          body: { revision: this.revision, rules: snap(this.rules).map((r) => ({ ...r, action: cleanAction(r.action) })), default_action: cleanAction(this.defaultAction) },
        }),
      );
      this.revision = d.revision;
      this.changes = d.changes;
      this.hasChanges = d.has_changes;
      if (this.policy) this.policy.draft = { ...d, rules: this.policy.draft.rules };
      this.savedAt = Date.now();
      this.saveState = this.dirty ? 'pending' : 'saved';
      this.updateChrome();
      return true;
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        await this.reloadAfterConflict();
        return false;
      }
      this.saveState = 'error';
      this.updateChrome();
      const msg = e instanceof ApiError && e.status === 422 ? `Draft not saved: ${Object.values(e.problem.errors ?? {})[0] ?? e.problem.detail ?? 'a rule is invalid.'}` : "Couldn't save the draft. Your edits are kept here; Lintel will retry on your next change.";
      toasts.error(msg, { label: 'Retry', run: () => { this.dirty = true; void this.flush(); } });
      return false;
    }
  }

  private async reloadAfterConflict() {
    try {
      const p = await unwrap(api.GET('/api/v1/policies/{policyId}', { params: { path: { policyId: this.id } } }));
      this.policy = p;
      this.applyDraft(p.draft);
      this.undoStack = [];
      this.saveState = 'conflict';
      toasts.error('Someone else changed this draft. Lintel loaded their version; your last edit was not saved.');
      this.evaluate();
    } catch {
      this.saveState = 'error';
    }
  }

  // ---- evaluation (server-side only) ------------------------------------
  scheduleEval = debounce(() => this.evaluate(), 150);

  evaluate() {
    void this.runSimulate();
    void this.runImpact();
  }

  private body() {
    return { rules: snap(this.rules).map((r) => ({ ...r, action: cleanAction(r.action) })), default_action: cleanAction(this.defaultAction) };
  }

  async runSimulate() {
    const c = this.simCtx;
    if (!c.user || !c.app_id || !c.zone_id) {
      this.sim = null;
      return;
    }
    const my = ++this.simSeq;
    this.simLoading = true;
    const t0 = performance.now();
    try {
      const r = await unwrap(
        api.POST('/api/v1/policies/{policyId}/simulate', {
          params: { path: { policyId: this.id } },
          body: { against: 'draft', ...this.body(), context: { user_id: c.user.id, app_id: c.app_id, zone_id: c.zone_id, country: c.country, platform: c.platform, risk: c.risk } },
        }),
      );
      if (my !== this.simSeq) return;
      this.sim = r;
      this.simError = null;
      this.lastEvalMs = Math.round(performance.now() - t0);
    } catch (e) {
      if (my !== this.simSeq) return;
      this.simError = e instanceof ApiError && e.status === 422 ? 'A rule in the draft is incomplete, so the simulator can’t run. Fix the highlighted rule.' : "The simulator couldn't run. Try again.";
    } finally {
      if (my === this.simSeq) this.simLoading = false;
    }
  }

  async runImpact() {
    const my = ++this.impSeq;
    this.impactLoading = true;
    const c = this.simCtx;
    const context = this.useSimCtx && c.zone_id ? { zone_id: c.zone_id, platform: c.platform, risk: c.risk } : undefined;
    try {
      const r = await unwrap(
        api.POST('/api/v1/policies/{policyId}/impact', {
          params: { path: { policyId: this.id } },
          body: { ...this.body(), context, expand_group_ids: this.expanded.length ? this.expanded.slice(0, 10) : undefined },
        }),
      );
      if (my !== this.impSeq) return;
      this.impact = r;
      this.impactError = null;
    } catch {
      if (my !== this.impSeq) return;
      this.impactError = 'Impact couldn’t be calculated. Your draft is saved.';
    } finally {
      if (my === this.impSeq) this.impactLoading = false;
    }
  }

  toggleExpand(groupId: string) {
    this.expanded = this.expanded.includes(groupId) ? this.expanded.filter((g) => g !== groupId) : [...this.expanded, groupId].slice(-10);
    void this.runImpact();
  }

  // ---- publish / discard / revert ---------------------------------------
  async publish(): Promise<'ok' | 'conflict' | 'error'> {
    const saved = await this.flush();
    if (!saved && this.saveState !== 'saved') return 'error';
    try {
      const v = await unwrap(
        api.POST('/api/v1/policies/{policyId}/versions', {
          params: { path: { policyId: this.id } },
          body: { based_on_version: this.publishedVersion, draft_revision: this.revision },
        }),
      );
      toasts.success(`Published v${v.version}.`);
      await this.reload();
      refs.loadPolicies(true).catch(() => {});
      return 'ok';
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        toasts.error(`Couldn't publish. Someone else published v${this.publishedVersion + 1} first. Reload the draft to review changes.`, { label: 'Reload', run: () => void this.reload() });
        return 'conflict';
      }
      if (e instanceof ApiError && e.status === 422) toasts.error('Nothing to publish: the draft matches the published version.');
      else toasts.error("Couldn't publish. Try again.");
      return 'error';
    }
  }

  async reload() {
    const p = await unwrap(api.GET('/api/v1/policies/{policyId}', { params: { path: { policyId: this.id } } }));
    this.policy = p;
    this.applyDraft(p.draft);
    this.undoStack = [];
    this.evaluate();
  }

  async discard() {
    this.scheduleSave.cancel();
    this.dirty = false;
    try {
      const d = await unwrap(api.DELETE('/api/v1/policies/{policyId}/draft', { params: { path: { policyId: this.id } } }));
      this.applyDraft(d);
      this.undoStack = [];
      toasts.success('Draft discarded.');
      refs.loadPolicies(true).catch(() => {});
      this.evaluate();
    } catch {
      toasts.error("Couldn't discard the draft. Try again.");
    }
  }

  /** Load an old version's rules into the draft (saved immediately). */
  async revertTo(version: number) {
    try {
      const v = await unwrap(api.GET('/api/v1/policies/{policyId}/versions/{version}', { params: { path: { policyId: this.id, version } } }));
      this.edit(() => snap(v.rules), { defaultAction: v.default_action });
      await this.flush();
      toasts.success(`Draft now matches v${version}. Review the impact, then publish.`);
    } catch {
      toasts.error(`Couldn't load v${version}. Try again.`);
    }
  }
}
