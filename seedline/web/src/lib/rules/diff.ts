// Structural diff between the working draft and the live rule set, for "Edited" / "was X" markers and the
// change count in the top bar. This compares rule definitions only; it never evaluates rules against data.
import type { Condition, Rule } from '../api/client';

export type CondStatus = { kind: 'same' } | { kind: 'new' } | { kind: 'changed'; was: Condition };

export interface RuleDiff {
  isNew: boolean;
  nameChanged: boolean;
  actionChanged: boolean;
  conds: CondStatus[];
  removed: Condition[];
  changes: number;
}

export function diffRule(rule: Rule, live: Rule | undefined): RuleDiff {
  if (!live) {
    return { isNew: true, nameChanged: false, actionChanged: false, conds: rule.conditions.map(() => ({ kind: 'new' })), removed: [], changes: 1 };
  }
  const used = new Set<number>();
  const pick = (c: Condition): number => {
    let idx = live.conditions.findIndex((l, i) => !used.has(i) && l.field === c.field && l.op === c.op);
    if (idx < 0) idx = live.conditions.findIndex((l, i) => !used.has(i) && l.field === c.field);
    return idx;
  };
  const conds: CondStatus[] = rule.conditions.map((c) => {
    const idx = pick(c);
    if (idx < 0) return { kind: 'new' };
    used.add(idx);
    const l = live.conditions[idx]!;
    return l.op === c.op && l.value === c.value ? { kind: 'same' } : { kind: 'changed', was: l };
  });
  const removed = live.conditions.filter((_, i) => !used.has(i));
  const nameChanged = rule.name !== live.name;
  const actionChanged = rule.action !== live.action;
  const changes =
    (nameChanged ? 1 : 0) + (actionChanged ? 1 : 0) + conds.filter((c) => c.kind !== 'same').length + removed.length;
  return { isNew: false, nameChanged, actionChanged, conds, removed, changes };
}

export function countChanges(rules: Rule[], live: Rule[]): number {
  const liveById = new Map(live.map((r) => [r.id, r]));
  let n = 0;
  for (const r of rules) n += diffRule(r, liveById.get(r.id)).changes;
  const ids = new Set(rules.map((r) => r.id));
  n += live.filter((r) => !ids.has(r.id)).length;
  const commonDraft = rules.filter((r) => liveById.has(r.id)).map((r) => r.id);
  const commonLive = live.filter((r) => ids.has(r.id)).map((r) => r.id);
  if (commonDraft.join() !== commonLive.join()) n += 1;
  return n;
}

export function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}
