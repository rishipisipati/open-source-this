import { KIND_META } from './studio.svelte';
import type { FlowNode, Process } from './types';

export interface Pt {
  x: number;
  y: number;
}

export function outPort(n: FlowNode): Pt {
  const m = KIND_META[n.kind];
  return { x: n.x + m.w, y: n.y + m.h / 2 };
}
export function inPort(n: FlowNode): Pt {
  const m = KIND_META[n.kind];
  return { x: n.x, y: n.y + m.h / 2 };
}

/** Smooth path between two ports. Back-links swing below both nodes. */
export function edgePath(a: Pt, b: Pt): { d: string; mid: Pt } {
  const dx = b.x - a.x;
  if (dx >= 12) {
    const c = Math.max(36, dx / 2);
    const d = `M${a.x},${a.y} C${a.x + c},${a.y} ${b.x - c},${b.y} ${b.x},${b.y}`;
    return { d, mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } };
  }
  const drop = Math.max(a.y, b.y) + 90;
  const d = `M${a.x},${a.y} C${a.x + 90},${a.y} ${a.x + 90},${drop} ${(a.x + b.x) / 2},${drop} S${b.x - 90},${b.y} ${b.x},${b.y}`;
  return { d, mid: { x: (a.x + b.x) / 2, y: drop } };
}

export function bounds(p: Process) {
  if (!p.nodes.length) return { x: 0, y: 0, w: 800, h: 500 };
  let x1 = Infinity,
    y1 = Infinity,
    x2 = -Infinity,
    y2 = -Infinity;
  for (const n of p.nodes) {
    const m = KIND_META[n.kind];
    x1 = Math.min(x1, n.x);
    y1 = Math.min(y1, n.y);
    x2 = Math.max(x2, n.x + m.w);
    y2 = Math.max(y2, n.y + m.h);
  }
  return { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
}
