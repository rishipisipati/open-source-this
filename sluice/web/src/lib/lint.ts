import { checkExpr } from './expr';
import type { Process } from './types';

export interface Issue {
  level: 'error' | 'warning';
  message: string;
  nodeId?: string;
  edgeId?: string;
}

export function lint(p: Process): Issue[] {
  const issues: Issue[] = [];
  const starts = p.nodes.filter((n) => n.kind === 'start');
  if (starts.length === 0) issues.push({ level: 'error', message: 'Add a Start node' });
  if (starts.length > 1)
    starts.slice(1).forEach((n) => issues.push({ level: 'error', message: 'Only one Start node is allowed', nodeId: n.id }));
  if (!p.nodes.some((n) => n.kind === 'end')) issues.push({ level: 'error', message: 'Add an End node' });

  const out = new Map<string, number>();
  for (const e of p.edges) out.set(e.from, (out.get(e.from) ?? 0) + 1);

  for (const n of p.nodes) {
    const o = out.get(n.id) ?? 0;
    if (n.kind !== 'end' && o === 0) issues.push({ level: 'error', message: `“${n.label}” leads nowhere`, nodeId: n.id });
    if (n.kind === 'end' && o > 0) issues.push({ level: 'warning', message: `End “${n.label}” has outgoing links`, nodeId: n.id });
    if ((n.kind === 'task' || n.kind === 'automation' || n.kind === 'start') && o > 1)
      issues.push({ level: 'warning', message: `“${n.label}” has ${o} exits — use a Decision to branch`, nodeId: n.id });
    if (n.kind === 'decision') {
      const outs = p.edges.filter((e) => e.from === n.id);
      if (outs.length > 0 && outs.length < 2)
        issues.push({ level: 'warning', message: `Decision “${n.label}” has a single branch`, nodeId: n.id });
      if (outs.length >= 2 && !outs.some((e) => e.isDefault || !e.condition?.trim()))
        issues.push({ level: 'warning', message: `Decision “${n.label}” has no default branch`, nodeId: n.id });
    }
    if (n.kind === 'task') {
      const keys = (n.fields ?? []).map((f) => f.key);
      if (keys.some((k) => !/^[A-Za-z_][A-Za-z0-9_]*$/.test(k)))
        issues.push({ level: 'error', message: `“${n.label}” has a field with an invalid key`, nodeId: n.id });
      if (new Set(keys).size !== keys.length)
        issues.push({ level: 'error', message: `“${n.label}” has duplicate field keys`, nodeId: n.id });
    }
    for (const a of n.assignments ?? []) {
      const err = a.expr.trim() ? checkExpr(a.expr) : 'empty expression';
      if (err) issues.push({ level: 'error', message: `“${n.label}”: ${a.key || '?'} — ${err}`, nodeId: n.id });
    }
  }

  for (const e of p.edges) {
    const from = p.nodes.find((n) => n.id === e.from);
    if (e.condition?.trim() && from?.kind === 'decision') {
      const err = checkExpr(e.condition);
      if (err) issues.push({ level: 'error', message: `Condition “${e.condition}”: ${err}`, edgeId: e.id });
    }
    if (p.nodes.find((n) => n.id === e.to)?.kind === 'start')
      issues.push({ level: 'error', message: 'Nothing may lead back into Start', edgeId: e.id });
  }

  // Reachability from start
  if (starts[0]) {
    const seen = new Set<string>([starts[0].id]);
    const queue = [starts[0].id];
    while (queue.length) {
      const id = queue.shift()!;
      for (const e of p.edges) if (e.from === id && !seen.has(e.to)) (seen.add(e.to), queue.push(e.to));
    }
    for (const n of p.nodes)
      if (!seen.has(n.id)) issues.push({ level: 'warning', message: `“${n.label}” is unreachable`, nodeId: n.id });
  }
  return issues;
}
