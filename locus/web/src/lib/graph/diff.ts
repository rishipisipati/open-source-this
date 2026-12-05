// Expression-list diff for History: matched by row id, compared by text (string compare, no parsing).
import type { Expression } from '../api/types';

export type DiffLine =
  | { op: 'add'; id: string; text: string }
  | { op: 'remove'; id: string; text: string }
  | { op: 'change'; id: string; before: string; after: string };

export function rowText(e: Expression): string {
  if (e.table) return `table ${e.table.columns.map((c) => c.name).join(', ')} (${Math.max(0, ...e.table.columns.map((c) => c.values.length))} rows)`;
  return e.text;
}

/** Lines that turn `from` (the version) into `to` (current). */
export function diffExpressions(from: Expression[], to: Expression[]): DiffLine[] {
  const a = new Map(from.map((e) => [e.id, e]));
  const b = new Map(to.map((e) => [e.id, e]));
  const out: DiffLine[] = [];
  for (const e of to) {
    const old = a.get(e.id);
    if (!old) out.push({ op: 'add', id: e.id, text: rowText(e) });
    else if (rowText(old) !== rowText(e) || JSON.stringify(old.table) !== JSON.stringify(e.table))
      out.push({ op: 'change', id: e.id, before: rowText(old), after: rowText(e) });
  }
  for (const e of from) if (!b.has(e.id)) out.push({ op: 'remove', id: e.id, text: rowText(e) });
  return out;
}
