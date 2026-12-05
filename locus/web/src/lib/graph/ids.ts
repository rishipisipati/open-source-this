// Client-generated expression ids (pattern ^[A-Za-z0-9_-]{1,36}$, unique within a graph).
let n = 0;
export function newId(): string {
  n += 1;
  return `r${Date.now().toString(36)}${n.toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
}

import type { Expression } from '../api/types';

/** Lowest palette slot (1-8) not used by another row; cycles when all are taken. */
export function nextColor(rows: Expression[]): number {
  const used = new Set(rows.map((r) => r.color).filter(Boolean));
  for (let i = 1; i <= 8; i++) if (!used.has(i)) return i;
  return (rows.length % 8) + 1;
}

/** Next free table column names x{n}, y{n} across the graph. */
export function nextTableNames(rows: Expression[]): [string, string] {
  const names = new Set(rows.flatMap((r) => r.table?.columns.map((c) => c.name) ?? []));
  for (let i = 1; i < 100; i++) if (!names.has(`x${i}`) && !names.has(`y${i}`)) return [`x${i}`, `y${i}`];
  return ['x99', 'y99'];
}
