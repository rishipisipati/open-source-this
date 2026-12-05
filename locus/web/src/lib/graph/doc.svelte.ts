// The open graph in the Workspace: reactive state, undo/redo, and autosave via
// PATCH /api/graphs/{id} with base_revision (409 -> conflict, network/5xx -> offline retry).
import { api, unwrap, ApiError, reason, API_BASE } from '../api/client';
import type { AssessmentProfile, Expression, Graph, GraphState, StaleRevisionProblem, VersionSummary } from '../api/types';

export type SaveStatus = 'saved' | 'dirty' | 'saving' | 'offline' | 'conflict' | 'error';

const SAVE_DEBOUNCE = 700;

export class GraphDoc {
  readonly id: number;
  title = $state('');
  revision = $state(1);
  shareSlug = $state<string | null>(null);
  shareProfile = $state<AssessmentProfile>({ mode: 'view', disabled: [] });
  sample = $state(false);
  state = $state<GraphState>() as GraphState;
  saveStatus = $state<SaveStatus>('saved');
  savedAt = $state<Date | null>(null);
  saveError = $state<string | null>(null);
  conflict = $state<StaleRevisionProblem | null>(null);
  lastCheckpoint = $state<VersionSummary | null>(null);
  canUndo = $state(false);
  canRedo = $state(false);

  private edits = 0;
  private savedEdits = 0;
  private titleDirty = false;
  private stateDirty = false;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private saving: Promise<boolean> | null = null;
  private backoff = 0;
  private undoStack: string[] = [];
  private redoStack: string[] = [];
  private lastMark = { key: '', at: 0 };

  constructor(g: Graph) {
    this.id = g.id;
    this.title = g.title;
    this.revision = g.revision;
    this.shareSlug = g.share_slug ?? null;
    this.shareProfile = g.share_profile ?? { mode: 'view', disabled: [] };
    this.sample = g.sample;
    this.state = $state.snapshot(g.state) as GraphState;
    this.savedAt = new Date(g.updated_at);
  }

  get dirty(): boolean {
    return this.edits !== this.savedEdits;
  }

  /** Record an undo point before a change. Calls with the same key within 1 s coalesce (typing). */
  mark(key = '') {
    const now = Date.now();
    if (key && key === this.lastMark.key && now - this.lastMark.at < 1000) {
      this.lastMark.at = now;
      return;
    }
    this.lastMark = { key, at: now };
    this.undoStack.push(JSON.stringify(this.state.expressions));
    if (this.undoStack.length > 200) this.undoStack.shift();
    this.redoStack = [];
    this.canUndo = true;
    this.canRedo = false;
  }

  undo() {
    const prev = this.undoStack.pop();
    if (prev == null) return;
    this.redoStack.push(JSON.stringify(this.state.expressions));
    this.state.expressions = JSON.parse(prev) as Expression[];
    this.lastMark = { key: '', at: 0 };
    this.canUndo = this.undoStack.length > 0;
    this.canRedo = true;
    this.changed();
  }

  redo() {
    const next = this.redoStack.pop();
    if (next == null) return;
    this.undoStack.push(JSON.stringify(this.state.expressions));
    this.state.expressions = JSON.parse(next) as Expression[];
    this.lastMark = { key: '', at: 0 };
    this.canUndo = true;
    this.canRedo = this.redoStack.length > 0;
    this.changed();
  }

  /** The state changed: schedule an autosave. */
  changed() {
    this.edits += 1;
    this.stateDirty = true;
    this.schedule();
  }

  rename(title: string) {
    const t = title.trim();
    if (!t || t === this.title) return;
    this.title = t;
    this.edits += 1;
    this.titleDirty = true;
    this.schedule(0);
  }

  private schedule(ms = SAVE_DEBOUNCE) {
    if (this.conflict) return;
    if (this.saveStatus !== 'saving' && this.saveStatus !== 'offline') this.saveStatus = 'dirty';
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.save(), ms);
  }

  /** Save now (Ctrl+S flushes before snapshotting). Resolves true when the server has everything. */
  async flush(): Promise<boolean> {
    clearTimeout(this.timer);
    if (this.saving) await this.saving;
    if (!this.dirty) return !this.conflict;
    return this.save();
  }

  private save(): Promise<boolean> {
    if (this.saving) return this.saving.then(() => (this.dirty ? this.save() : true));
    if (this.conflict) return Promise.resolve(false);
    if (!this.dirty) {
      this.saveStatus = 'saved';
      return Promise.resolve(true);
    }
    this.saving = this.doSave().finally(() => (this.saving = null));
    return this.saving;
  }

  private async doSave(): Promise<boolean> {
    const at = this.edits;
    const sendState = this.stateDirty;
    const sendTitle = this.titleDirty;
    const body: { base_revision: number; title?: string; state?: GraphState } = { base_revision: this.revision };
    if (sendTitle) body.title = this.title;
    if (sendState || !sendTitle) body.state = $state.snapshot(this.state) as GraphState;
    this.saveStatus = 'saving';
    try {
      const r = await unwrap(api.PATCH('/api/graphs/{id}', { params: { path: { id: this.id } }, body }));
      this.revision = r.revision;
      // local clock: a save this tab just made is "just now" even if server and client clocks disagree
      this.savedAt = new Date();
      if (r.checkpoint) this.lastCheckpoint = r.checkpoint;
      this.backoff = 0;
      this.saveError = null;
      if (this.edits === at) {
        this.savedEdits = at;
        this.stateDirty = false;
        this.titleDirty = false;
        this.saveStatus = 'saved';
      } else {
        // more edits arrived while saving: keep only what changed since and save again
        this.savedEdits = at;
        if (sendTitle && body.title === this.title) this.titleDirty = false;
        this.edits = Math.max(this.edits, at + 1);
        this.schedule(SAVE_DEBOUNCE);
      }
      return this.edits === at;
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        this.conflict = (e.problem as StaleRevisionProblem | null) ?? { type: 'stale', title: 'Conflict', status: 409 };
        this.saveStatus = 'conflict';
        return false;
      }
      if (e instanceof ApiError && (e.status === 0 || e.status >= 500 || e.status === 429)) {
        this.saveStatus = 'offline';
        this.backoff = Math.min(30_000, this.backoff ? this.backoff * 2 : 2000);
        clearTimeout(this.timer);
        this.timer = setTimeout(() => void this.save(), e.retryAfter ? e.retryAfter * 1000 : this.backoff);
        return false;
      }
      this.saveStatus = 'error';
      this.saveError = reason(e);
      return false;
    }
  }

  /** Replace everything from a fresh server copy (conflict Reload, restore). */
  reset(g: Graph) {
    clearTimeout(this.timer);
    this.title = g.title;
    this.revision = g.revision;
    this.shareSlug = g.share_slug ?? null;
    this.shareProfile = g.share_profile ?? { mode: 'view', disabled: [] };
    this.state = $state.snapshot(g.state) as GraphState;
    this.conflict = null;
    this.edits = this.savedEdits = 0;
    this.stateDirty = this.titleDirty = false;
    this.saveStatus = 'saved';
    this.savedAt = new Date(g.updated_at);
    this.undoStack = [];
    this.redoStack = [];
    this.canUndo = this.canRedo = false;
  }

  /** Best-effort save while the page unloads (fetch keepalive outlives the document). */
  flushKeepalive() {
    if (!this.dirty || this.conflict) return;
    clearTimeout(this.timer);
    const body = { base_revision: this.revision, title: this.titleDirty ? this.title : undefined, state: $state.snapshot(this.state) };
    try {
      void fetch(`${API_BASE}/api/graphs/${this.id}`, {
        method: 'PATCH',
        keepalive: true,
        credentials: 'include',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(body),
      });
    } catch {
      /* page is going away; nothing else to do */
    }
  }

  dispose() {
    clearTimeout(this.timer);
  }
}
