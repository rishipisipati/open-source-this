import { api } from './api';
import { coverage, coverageScore, gaps } from './engine/coverage';
import { forecastWeek, requiredStaff } from './engine/forecast';
import { laborCost, validate } from './engine/rules';
import { autoSchedule, type ScheduleScope } from './engine/scheduler';
import { demandHistory, seedDoc } from './engine/seed';
import { fmt } from './engine/time';
import type { Day, Shift, WorkspaceDoc } from './engine/types';

const KEY = 'shiftloom:v1';
export type View = 'schedule' | 'forecast' | 'team' | 'rules';
export type SyncState = 'local' | 'saving' | 'synced' | 'offline' | 'conflict';

function initial(): WorkspaceDoc {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      const d = JSON.parse(raw) as WorkspaceDoc;
      if (d.schema === 1) return d;
    }
  } catch {
    /* storage blocked: fall through to the seed */
  }
  const d = seedDoc();
  const hist = demandHistory(d.location.open, d.location.close);
  const req = requiredStaff(forecastWeek(hist, d.location.open, d.events, d.adjust), d.roles);
  d.shifts = autoSchedule(d, req).shifts;
  return d;
}

class Workspace {
  doc = $state<WorkspaceDoc>(initial());
  view = $state<View>('schedule');
  day = $state<Day>(0);
  selectedId = $state<string | null>(null);
  drawRole = $state<string>('bar');
  sync = $state<SyncState>('local');
  online = $state(false);
  toast = $state<{ text: string; tone: 'ok' | 'warn'; undo?: boolean } | null>(null);
  help = $state(false);

  history = $derived(demandHistory(this.doc.location.open, this.doc.location.close));
  forecast = $derived(forecastWeek(this.history, this.doc.location.open, this.doc.events, this.doc.adjust));
  required = $derived(requiredStaff(this.forecast, this.doc.roles));
  cov = $derived(coverage(this.doc.shifts, this.doc.roles, this.doc.location.open, this.doc.location.close));
  gaps = $derived(gaps(this.required, this.cov, this.doc.roles, this.doc.location.open));
  violations = $derived(validate(this.doc));
  cost = $derived(laborCost(this.doc.shifts, this.doc.employees, this.doc.rules));
  coverageScore = $derived(coverageScore(this.required, this.cov));
  transactions = $derived(this.forecast.map((d) => d.reduce((a, s) => a + s.mean, 0)));
  sales = $derived(this.transactions.reduce((a, b) => a + b, 0) * this.doc.location.avgTicket);
  hours = $derived(this.doc.shifts.reduce((a, s) => a + (s.end - s.start) / 60, 0));
  selected = $derived(this.doc.shifts.find((s) => s.id === this.selectedId) ?? null);

  private undoStack: string[] = [];
  private redoStack: string[] = [];
  private version = 0;
  private lastKey: string | undefined;
  private lastAt = 0;
  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  private toastTimer: ReturnType<typeof setTimeout> | undefined;

  /** Snapshot → mutate → persist. Every user edit goes through here so undo works everywhere. */
  edit(fn: (d: WorkspaceDoc) => void, coalesceKey?: string) {
    const now = Date.now();
    const merge = coalesceKey && coalesceKey === this.lastKey && now - this.lastAt < 1500;
    this.lastKey = coalesceKey;
    this.lastAt = now;
    if (!merge) this.undoStack.push(JSON.stringify($state.snapshot(this.doc)));
    if (this.undoStack.length > 100) this.undoStack.shift();
    this.redoStack = [];
    fn(this.doc);
    this.persist();
  }

  undo() {
    const prev = this.undoStack.pop();
    if (!prev) return this.say('Nothing to undo', 'warn');
    this.redoStack.push(JSON.stringify($state.snapshot(this.doc)));
    this.doc = JSON.parse(prev);
    this.persist();
    this.say('Undone');
  }

  redo() {
    const next = this.redoStack.pop();
    if (!next) return;
    this.undoStack.push(JSON.stringify($state.snapshot(this.doc)));
    this.doc = JSON.parse(next);
    this.persist();
    this.say('Redone');
  }

  say(text: string, tone: 'ok' | 'warn' = 'ok', undo = false) {
    this.toast = { text, tone, undo };
    clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => (this.toast = null), 4200);
  }

  persist() {
    try {
      localStorage.setItem(KEY, JSON.stringify($state.snapshot(this.doc)));
    } catch {
      /* ignore */
    }
    if (!this.online) return;
    this.sync = 'saving';
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => this.push(), 700);
  }

  private async push() {
    try {
      const r = await api.save($state.snapshot(this.doc) as WorkspaceDoc, this.version);
      this.version = r.version;
      this.sync = 'synced';
    } catch (e) {
      const status = (e as { status?: number }).status;
      if (status === 409) {
        const remote = await api.load();
        if (remote) {
          this.version = remote.version;
          this.doc = remote.doc;
          this.sync = 'synced';
          this.say('Another session saved first. Loaded the latest version.', 'warn');
        }
      } else {
        this.sync = 'offline';
      }
    }
  }

  async connect() {
    this.online = await api.health();
    if (!this.online) {
      this.sync = 'local';
      return;
    }
    try {
      const remote = await api.load();
      if (remote) {
        this.version = remote.version;
        this.doc = remote.doc;
        this.sync = 'synced';
      } else {
        await this.push();
      }
    } catch {
      this.sync = 'offline';
    }
  }

  // ---- shift operations -------------------------------------------------
  addShift(s: Omit<Shift, 'id'>) {
    const id = Math.random().toString(36).slice(2, 10);
    this.edit((d) => d.shifts.push({ ...s, id }));
    this.selectedId = id;
    return id;
  }

  updateShift(id: string, patch: Partial<Shift>) {
    this.edit((d) => {
      const s = d.shifts.find((x) => x.id === id);
      if (s) Object.assign(s, patch, { reason: patch.reason ?? (s.reason && !('start' in patch || 'end' in patch || 'employeeId' in patch) ? s.reason : undefined) });
    });
  }

  deleteShift(id: string) {
    this.edit((d) => (d.shifts = d.shifts.filter((s) => s.id !== id)));
    if (this.selectedId === id) this.selectedId = null;
    this.say('Shift removed', 'ok', true);
  }

  runAuto(scope: ScheduleScope, label: string) {
    const res = autoSchedule($state.snapshot(this.doc) as WorkspaceDoc, this.required, scope);
    this.edit((d) => (d.shifts = res.shifts));
    const left = res.unfilled.length;
    this.say(
      `${label}: ${res.added.length} shift${res.added.length === 1 ? '' : 's'} added` +
        (left ? `, ${left} window${left === 1 ? '' : 's'} nobody can cover` : ''),
      left ? 'warn' : 'ok',
      true
    );
    return res;
  }

  fillGap(day: number, roleId: string, start: number, end: number) {
    const role = this.doc.roles.find((r) => r.id === roleId)?.name ?? roleId;
    const res = this.runAuto({ days: [day], roleId, from: start, to: end, keepAll: true }, `${role} ${fmt(start)}–${fmt(end)}`);
    if (res.added[0]) this.selectedId = res.added[0].id;
  }

  async publish() {
    const snap = $state.snapshot(this.doc) as WorkspaceDoc;
    const at = new Date().toISOString();
    this.edit((d) => (d.published = { at, shifts: snap.shifts }));
    if (this.online) {
      try {
        clearTimeout(this.saveTimer);
        const r = await api.publish($state.snapshot(this.doc) as WorkspaceDoc);
        this.version = r.version;
        this.sync = 'synced';
        this.say('Published. Calendar feeds are live for every employee.');
        return;
      } catch {
        this.say('Saved as published locally; the server could not be reached.', 'warn');
        return;
      }
    }
    this.say('Published locally. Run the backend to serve calendar feeds.');
  }

  reset() {
    try {
      localStorage.removeItem(KEY);
    } catch {
      /* ignore */
    }
    const fresh = initial();
    this.edit((d) => Object.assign(d, fresh));
    this.selectedId = null;
    this.say('Demo data restored', 'ok', true);
  }
}

export const ws = new Workspace();
