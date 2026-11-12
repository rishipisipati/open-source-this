import { uid } from './engine';
import { lint } from './lint';
import { blankProcess, expenseTemplate, onboardingTemplate } from './templates';
import type { FlowEdge, FlowNode, NodeKind, Process } from './types';

export type Mode = 'design' | 'simulate' | 'run';
export type Selection = { type: 'node' | 'edge'; id: string } | null;

const STORE_KEY = 'sluice.processes.v1';

function load(): Process[] {
  try {
    const raw = localStorage.getItem(STORE_KEY);
    if (raw) {
      const list = JSON.parse(raw) as Process[];
      if (Array.isArray(list) && list.length) return list;
    }
  } catch {
    /* ignore */
  }
  return [expenseTemplate(), onboardingTemplate()];
}

export const KIND_META: Record<NodeKind, { label: string; hint: string; w: number; h: number }> = {
  start: { label: 'Start', hint: 'Where every run begins', w: 124, h: 48 },
  task: { label: 'Human task', hint: 'A form someone fills in', w: 180, h: 88 },
  decision: { label: 'Decision', hint: 'Branch on a condition', w: 140, h: 76 },
  automation: { label: 'Automation', hint: 'Compute & set variables', w: 180, h: 80 },
  end: { label: 'End', hint: 'A finished outcome', w: 124, h: 48 }
};

class Studio {
  processes = $state<Process[]>(load());
  activeId = $state<string>('');
  selection = $state<Selection>(null);
  mode = $state<Mode>('design');
  view = $state({ x: 40, y: 60, zoom: 1 });
  /** Node ids lit up by the simulator / inspection, in visit order. */
  trail = $state<string[]>([]);
  trailEdges = $state<string[]>([]);
  activeNode = $state<string | null>(null);
  toast = $state<{ msg: string; tone: 'ok' | 'err' } | null>(null);

  #undo: string[] = [];
  #redo: string[] = [];
  #toastTimer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    this.activeId = this.processes[0].id;
  }

  get active(): Process {
    return this.processes.find((p) => p.id === this.activeId) ?? this.processes[0];
  }
  get issues() {
    return lint(this.active);
  }
  get selectedNode(): FlowNode | undefined {
    const s = this.selection;
    return s?.type === 'node' ? this.active.nodes.find((n) => n.id === s.id) : undefined;
  }
  get selectedEdge(): FlowEdge | undefined {
    const s = this.selection;
    return s?.type === 'edge' ? this.active.edges.find((e) => e.id === s.id) : undefined;
  }
  get canUndo() {
    return this.#undo.length > 0;
  }

  persist() {
    try {
      localStorage.setItem(STORE_KEY, JSON.stringify(this.processes));
    } catch {
      /* ignore quota */
    }
  }

  notify(msg: string, tone: 'ok' | 'err' = 'ok') {
    this.toast = { msg, tone };
    clearTimeout(this.#toastTimer);
    this.#toastTimer = setTimeout(() => (this.toast = null), 2600);
  }

  /** Snapshot the active process before a mutation so it can be undone. */
  checkpoint() {
    this.#undo.push(JSON.stringify(this.active));
    if (this.#undo.length > 100) this.#undo.shift();
    this.#redo = [];
  }
  touch() {
    this.active.updatedAt = new Date().toISOString();
  }
  #replaceActive(json: string) {
    const p = JSON.parse(json) as Process;
    const i = this.processes.findIndex((x) => x.id === p.id);
    if (i >= 0) this.processes[i] = p;
    if (this.selection?.type === 'node' && !p.nodes.some((n) => n.id === this.selection!.id)) this.selection = null;
    if (this.selection?.type === 'edge' && !p.edges.some((e) => e.id === this.selection!.id)) this.selection = null;
  }
  undo() {
    const prev = this.#undo.pop();
    if (!prev) return;
    this.#redo.push(JSON.stringify(this.active));
    this.#replaceActive(prev);
  }
  redo() {
    const next = this.#redo.pop();
    if (!next) return;
    this.#undo.push(JSON.stringify(this.active));
    this.#replaceActive(next);
  }

  open(id: string) {
    this.activeId = id;
    this.selection = null;
    this.#undo = [];
    this.#redo = [];
    this.clearTrail();
    this.fitRequested++;
  }
  fitRequested = $state(0);

  createProcess(kind: 'blank' | 'expense' | 'onboarding' = 'blank') {
    const id = uid('proc_');
    const p = kind === 'expense' ? expenseTemplate(id) : kind === 'onboarding' ? onboardingTemplate(id) : blankProcess(id);
    this.processes.push(p);
    this.open(id);
    this.mode = 'design';
  }
  duplicate(id: string) {
    const src = this.processes.find((p) => p.id === id);
    if (!src) return;
    const copy: Process = { ...JSON.parse(JSON.stringify(src)), id: uid('proc_'), name: `${src.name} copy`, version: 1 };
    this.processes.push(copy);
    this.open(copy.id);
  }
  removeProcess(id: string) {
    if (this.processes.length <= 1) return this.notify('Keep at least one process', 'err');
    this.processes = this.processes.filter((p) => p.id !== id);
    if (this.activeId === id) this.open(this.processes[0].id);
  }

  addNode(kind: NodeKind, x: number, y: number): FlowNode {
    this.checkpoint();
    const meta = KIND_META[kind];
    const count = this.active.nodes.filter((n) => n.kind === kind).length + 1;
    const node: FlowNode = {
      id: uid('n_'),
      kind,
      x: Math.round((x - meta.w / 2) / 10) * 10,
      y: Math.round((y - meta.h / 2) / 10) * 10,
      label: kind === 'task' ? `Task ${count}` : kind === 'decision' ? 'Decide' : kind === 'automation' ? 'Automate' : meta.label
    };
    if (kind === 'task') node.fields = [{ key: 'notes', label: 'Notes', type: 'text' }];
    if (kind === 'automation') node.assignments = [{ key: 'result', expr: '1 + 1' }];
    this.active.nodes.push(node);
    this.selection = { type: 'node', id: node.id };
    this.touch();
    return node;
  }

  connect(from: string, to: string) {
    if (from === to) return;
    const p = this.active;
    if (p.edges.some((e) => e.from === from && e.to === to)) return;
    const target = p.nodes.find((n) => n.id === to);
    if (target?.kind === 'start') return this.notify('Start can’t have incoming links', 'err');
    const source = p.nodes.find((n) => n.id === from);
    if (source?.kind === 'end') return this.notify('End nodes finish the run', 'err');
    this.checkpoint();
    const edge: FlowEdge = { id: uid('e_'), from, to };
    if (source?.kind === 'decision') {
      const siblings = p.edges.filter((e) => e.from === from);
      if (siblings.length === 0) edge.condition = 'true';
      else if (!siblings.some((e) => e.isDefault)) edge.isDefault = true;
      else edge.condition = 'true';
    }
    p.edges.push(edge);
    this.selection = { type: 'edge', id: edge.id };
    this.touch();
  }

  deleteSelection() {
    const s = this.selection;
    if (!s) return;
    const p = this.active;
    this.checkpoint();
    if (s.type === 'node') {
      p.nodes = p.nodes.filter((n) => n.id !== s.id);
      p.edges = p.edges.filter((e) => e.from !== s.id && e.to !== s.id);
    } else {
      p.edges = p.edges.filter((e) => e.id !== s.id);
    }
    this.selection = null;
    this.touch();
  }

  setDefaultEdge(edgeId: string) {
    const p = this.active;
    const edge = p.edges.find((e) => e.id === edgeId);
    if (!edge) return;
    this.checkpoint();
    for (const e of p.edges) if (e.from === edge.from) e.isDefault = e.id === edgeId;
    this.touch();
  }

  clearTrail() {
    this.trail = [];
    this.trailEdges = [];
    this.activeNode = null;
  }

  exportJson() {
    const p = this.active;
    const blob = new Blob([JSON.stringify(p, null, 2)], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `${p.name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}.sluice.json`;
    a.click();
    URL.revokeObjectURL(a.href);
  }
  importJson(text: string) {
    try {
      const p = JSON.parse(text) as Process;
      if (!Array.isArray(p.nodes) || !Array.isArray(p.edges)) throw new Error('Not a Sluice process');
      p.id = uid('proc_');
      p.version = 1;
      p.name ||= 'Imported process';
      p.description ||= '';
      this.processes.push(p);
      this.open(p.id);
      this.notify(`Imported “${p.name}”`);
    } catch (e) {
      this.notify((e as Error).message, 'err');
    }
  }
}

export const studio = new Studio();
