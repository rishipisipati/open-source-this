/**
 * Where published processes run. `LocalRuntime` keeps everything in the
 * browser (zero-setup, offline); `ServerRuntime` talks to the Rust engine so
 * a whole team shares one inbox. The UI is identical for both.
 */
import { completeTask, startInstance } from './engine';
import type { Instance, Process, Task, Vars } from './types';

export interface Runtime {
  kind: 'local' | 'server';
  publish(p: Process): Promise<Process>;
  published(): Promise<Process[]>;
  instances(): Promise<Instance[]>;
  start(processId: string, vars?: Vars): Promise<Instance>;
  complete(instanceId: string, data: Record<string, unknown>): Promise<Instance>;
}

export function tasksFrom(instances: Instance[], defs: Map<string, Process>): Task[] {
  const out: Task[] = [];
  for (const i of instances) {
    if (i.status !== 'waiting' || !i.current) continue;
    const def = defs.get(`${i.processId}@${i.processVersion}`);
    const node = def?.nodes.find((n) => n.id === i.current);
    if (!node) continue;
    out.push({
      instanceId: i.id,
      processName: i.processName,
      nodeId: node.id,
      label: node.label,
      assignee: node.assignee,
      fields: node.fields ?? [],
      vars: i.vars,
      since: i.updatedAt
    });
  }
  return out.sort((a, b) => a.since.localeCompare(b.since));
}

function read<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}
function write(key: string, v: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(v));
  } catch {
    /* storage full or disabled — runtime still works in memory */
  }
}

export class LocalRuntime implements Runtime {
  kind = 'local' as const;
  #defs: Record<string, Process> = read('sluice.defs', {});
  #runs: Instance[] = read('sluice.runs', []);

  #save() {
    write('sluice.defs', this.#defs);
    write('sluice.runs', this.#runs);
  }
  #latest(processId: string): Process | undefined {
    return Object.values(this.#defs)
      .filter((d) => d.id === processId)
      .sort((a, b) => b.version - a.version)[0];
  }
  async publish(p: Process) {
    const prev = this.#latest(p.id);
    const snap: Process = structuredClone({ ...$snapshotSafe(p), version: (prev?.version ?? 0) + 1, updatedAt: new Date().toISOString() });
    this.#defs[`${snap.id}@${snap.version}`] = snap;
    this.#save();
    return snap;
  }
  async published() {
    return Object.values(this.#defs);
  }
  async instances() {
    return [...this.#runs].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
  }
  async start(processId: string, vars: Vars = {}) {
    const def = this.#latest(processId);
    if (!def) throw new Error('Publish the process first');
    const inst = startInstance(def, vars);
    this.#runs.push(inst);
    this.#save();
    return inst;
  }
  async complete(instanceId: string, data: Record<string, unknown>) {
    const idx = this.#runs.findIndex((r) => r.id === instanceId);
    if (idx < 0) throw new Error('Run not found');
    const run = this.#runs[idx];
    const def = this.#defs[`${run.processId}@${run.processVersion}`];
    if (!def) throw new Error('Process version missing');
    const next = completeTask(def, run, data);
    if (next.status === 'failed' && next.error?.startsWith('Invalid input')) throw new Error(next.error);
    this.#runs[idx] = next;
    this.#save();
    return next;
  }
}

/** Plain-object copy that survives Svelte $state proxies. */
function $snapshotSafe<T>(v: T): T {
  return JSON.parse(JSON.stringify(v));
}

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`/api${path}`, {
    ...init,
    headers: { 'content-type': 'application/json', ...(init?.headers ?? {}) }
  });
  if (!res.ok) {
    let msg = `${res.status} ${res.statusText}`;
    try {
      const body = await res.json();
      if (body?.error) msg = body.error;
    } catch {
      /* not json */
    }
    throw new Error(msg);
  }
  return res.json() as Promise<T>;
}

export class ServerRuntime implements Runtime {
  kind = 'server' as const;
  publish(p: Process) {
    return api<Process>(`/processes/${encodeURIComponent(p.id)}`, { method: 'PUT', body: JSON.stringify($snapshotSafe(p)) });
  }
  published() {
    return api<Process[]>('/definitions');
  }
  instances() {
    return api<Instance[]>('/instances');
  }
  start(processId: string, vars: Vars = {}) {
    return api<Instance>(`/processes/${encodeURIComponent(processId)}/instances`, {
      method: 'POST',
      body: JSON.stringify({ vars })
    });
  }
  complete(instanceId: string, data: Record<string, unknown>) {
    return api<Instance>(`/instances/${encodeURIComponent(instanceId)}/complete`, {
      method: 'POST',
      body: JSON.stringify({ data })
    });
  }
}

export async function detectRuntime(): Promise<Runtime> {
  try {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 1200);
    const res = await fetch('/api/health', { signal: ctrl.signal });
    clearTimeout(timer);
    if (res.ok) {
      const body = await res.json();
      if (body?.engine === 'sluice') return new ServerRuntime();
    }
  } catch {
    /* fall through */
  }
  return new LocalRuntime();
}
