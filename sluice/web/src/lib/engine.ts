/**
 * Single-token process engine. The Rust backend implements the same rules
 * (server/src/engine.rs) so a process simulated in the browser behaves
 * identically once published.
 */
import { evalExpr, truthy } from './expr';
import type { FlowEdge, FlowNode, FormField, Instance, Process, Value, Vars } from './types';

export const MAX_STEPS = 500;

const now = () => new Date().toISOString();

export function uid(prefix = ''): string {
  const r = crypto.getRandomValues(new Uint32Array(2));
  return prefix + r[0].toString(36) + r[1].toString(36).slice(0, 4);
}

export function outgoing(p: Process, nodeId: string): FlowEdge[] {
  return p.edges.filter((e) => e.from === nodeId);
}

export function findStart(p: Process): FlowNode | undefined {
  return p.nodes.find((n) => n.kind === 'start');
}

export function coerceField(f: FormField, raw: unknown): Value {
  if (raw === undefined || raw === '') return f.type === 'boolean' ? false : null;
  switch (f.type) {
    case 'number': {
      const n = typeof raw === 'number' ? raw : Number(raw);
      return Number.isFinite(n) ? n : null;
    }
    case 'boolean':
      return raw === true || raw === 'true' || raw === 'on';
    default:
      return String(raw);
  }
}

export function validateForm(fields: FormField[], data: Record<string, unknown>): Record<string, string> {
  const errs: Record<string, string> = {};
  for (const f of fields) {
    const v = coerceField(f, data[f.key]);
    if (f.type === 'number' && data[f.key] !== '' && data[f.key] !== undefined && data[f.key] !== null && v === null)
      errs[f.key] = 'Must be a number';
    else if (f.required && f.type !== 'boolean' && (v === null || v === '')) errs[f.key] = 'Required';
    else if (f.type === 'select' && v !== null && f.options && !f.options.includes(String(v)))
      errs[f.key] = 'Pick one of the options';
  }
  return errs;
}

export function newInstance(p: Process, vars: Vars = {}): Instance {
  const start = findStart(p);
  const t = now();
  return {
    id: uid('run_'),
    processId: p.id,
    processName: p.name,
    processVersion: p.version,
    status: start ? 'running' : 'failed',
    current: start?.id ?? null,
    vars: { ...vars },
    history: [],
    error: start ? undefined : 'Process has no start node',
    createdAt: t,
    updatedAt: t
  };
}

function fail(inst: Instance, msg: string): Instance {
  return { ...inst, status: 'failed', error: msg, updatedAt: now() };
}

/**
 * Executes exactly one node. Returns the new instance (never mutates).
 * `input` is the submitted form data when the instance is waiting at a task.
 */
export function stepOnce(p: Process, inst: Instance, input?: Record<string, unknown>): Instance {
  if (inst.status === 'completed' || inst.status === 'failed' || !inst.current) return inst;
  const node = p.nodes.find((n) => n.id === inst.current);
  if (!node) return fail(inst, `Node ${inst.current} no longer exists`);

  const vars: Vars = { ...inst.vars };
  let note: string | undefined;
  let edge: FlowEdge | undefined;
  const outs = outgoing(p, node.id);

  try {
    switch (node.kind) {
      case 'end': {
        return {
          ...inst,
          status: 'completed',
          current: null,
          history: [...inst.history, { nodeId: node.id, label: node.label, kind: node.kind, at: now() }],
          updatedAt: now()
        };
      }
      case 'task': {
        if (!input) return { ...inst, status: 'waiting', updatedAt: now() };
        const fields = node.fields ?? [];
        const errs = validateForm(fields, input);
        const keys = Object.keys(errs);
        if (keys.length) throw new Error(`Invalid input: ${keys.map((k) => `${k} (${errs[k]})`).join(', ')}`);
        for (const f of fields) vars[f.key] = coerceField(f, input[f.key]);
        note = fields.length ? fields.map((f) => `${f.key} = ${JSON.stringify(vars[f.key])}`).join(', ') : 'Done';
        edge = outs[0];
        break;
      }
      case 'automation': {
        const parts: string[] = [];
        for (const a of node.assignments ?? []) {
          if (!a.key.trim()) continue;
          vars[a.key.trim()] = evalExpr(a.expr, vars);
          parts.push(`${a.key} = ${JSON.stringify(vars[a.key.trim()])}`);
        }
        note = parts.join(', ') || undefined;
        edge = outs[0];
        break;
      }
      case 'decision': {
        for (const e of outs) {
          if (e.isDefault || !e.condition?.trim()) continue;
          if (truthy(evalExpr(e.condition, vars))) {
            edge = e;
            note = `${e.condition} → true`;
            break;
          }
        }
        if (!edge) {
          edge = outs.find((e) => e.isDefault) ?? outs.find((e) => !e.condition?.trim());
          if (edge) note = 'no condition matched → default';
        }
        if (!edge) throw new Error(`No branch of "${node.label}" matched and there is no default`);
        break;
      }
      case 'start':
        edge = outs[0];
        break;
    }
  } catch (e) {
    return fail(inst, (e as Error).message);
  }

  if (!edge) return fail({ ...inst, vars }, `"${node.label}" has no outgoing connection`);

  return {
    ...inst,
    status: 'running',
    vars,
    current: edge.to,
    history: [...inst.history, { nodeId: node.id, label: node.label, kind: node.kind, at: now(), via: edge.id, note }],
    updatedAt: now()
  };
}

/** Runs until the instance waits for a human, completes or fails. */
export function runUntilBlocked(p: Process, inst: Instance, input?: Record<string, unknown>): Instance {
  let cur = inst;
  let pending = input;
  for (let i = 0; i < MAX_STEPS; i++) {
    const next = stepOnce(p, cur, pending);
    pending = undefined;
    if (next.status !== 'running') return next;
    cur = next;
  }
  return fail(cur, `Stopped after ${MAX_STEPS} steps — is there an infinite loop?`);
}

export function startInstance(p: Process, vars: Vars = {}): Instance {
  return runUntilBlocked(p, newInstance(p, vars));
}

export function completeTask(p: Process, inst: Instance, input: Record<string, unknown>): Instance {
  if (inst.status !== 'waiting') throw new Error('Instance is not waiting for a task');
  return runUntilBlocked(p, inst, input);
}
