// Canvas-side graph model: shapes, node metadata (labels, ports, keys) and edit helpers.
// Structural editing only. Validation, counts and traces always come from the API.
import type { Graph, NodeType, Port, RuleGroup } from '../api/types';

export type Unit = 'minutes' | 'hours' | 'days';
export interface NodeConfig {
  // entry
  segment_id?: number | null;
  trigger_event?: string | null;
  re_entry?: 'never' | 'after_exit';
  // message
  template_id?: number | null;
  // delay (amount/unit) and wait timeout
  amount?: number;
  unit?: Unit;
  // split
  rule?: RuleGroup;
  // wait
  event?: string;
  timeout?: { amount: number; unit: Unit };
  event_label?: string;
  timeout_label?: string;
  // holdout
  percent?: number;
  seed?: number;
  // exit
  reason?: string;
}
export interface GNode {
  id: string;
  type: NodeType;
  title: string;
  position: { x: number; y: number };
  config: NodeConfig;
}
export interface GEdge {
  from: string;
  port: Port;
  to: string;
}
export interface DraftGraph {
  goal: Graph['goal'];
  nodes: GNode[];
  edges: GEdge[];
}

export const NODE_W = 140;
export const NODE_H = 72;

export interface NodeMeta {
  type: NodeType;
  label: string;
  key: string;
  ports: Port[];
}
export const NODE_TYPES: NodeMeta[] = [
  { type: 'entry', label: 'Entry', key: 'e', ports: ['out'] },
  { type: 'message', label: 'Message', key: 'm', ports: ['out'] },
  { type: 'delay', label: 'Delay', key: 'd', ports: ['out'] },
  { type: 'split', label: 'Split', key: 's', ports: ['yes', 'no'] },
  { type: 'wait', label: 'Wait for event', key: 'w', ports: ['event', 'timeout'] },
  { type: 'holdout', label: 'Holdout', key: 'h', ports: ['treat', 'held'] },
  { type: 'exit', label: 'Exit', key: 'x', ports: [] },
];
export const META: Record<NodeType, NodeMeta> = Object.fromEntries(NODE_TYPES.map((m) => [m.type, m])) as Record<NodeType, NodeMeta>;

export function fromApi(g: Graph): DraftGraph {
  return structuredClone({ goal: g.goal ?? null, nodes: g.nodes as unknown as GNode[], edges: g.edges as GEdge[] });
}
export function toApi(g: DraftGraph): Graph {
  return g as unknown as Graph;
}

/** Port label shown inside the node edge (wait labels come from the node's config). */
export function portLabel(n: GNode, p: Port): string {
  if (n.type === 'wait') return p === 'event' ? n.config.event_label || 'event' : n.config.timeout_label || 'timeout';
  if (p === 'out') return '';
  return p;
}

/** Y offset of a port from the node top. */
export function portY(n: GNode, p: Port | 'in'): number {
  const ports = META[n.type].ports;
  if (p === 'in' || ports.length < 2) return NODE_H / 2;
  return NODE_H / 2 + (ports.indexOf(p) === 0 ? -14 : 14);
}

export function defaultConfig(type: NodeType): NodeConfig {
  switch (type) {
    case 'entry': return { segment_id: null, trigger_event: null, re_entry: 'never' };
    case 'message': return { template_id: null };
    case 'delay': return { amount: 1, unit: 'days' };
    case 'split': return { rule: { combinator: 'and', conditions: [{ kind: 'attribute', attribute: 'plan', operator: 'eq', value: 'pro' }] } };
    case 'wait': return { event: 'purchase', timeout: { amount: 3, unit: 'hours' }, event_label: 'bought', timeout_label: 'timeout' };
    case 'holdout': return { percent: 10, seed: 7 };
    case 'exit': return { reason: 'done' };
  }
}

export function defaultTitle(type: NodeType): string {
  return { entry: 'Entry', message: 'Message', delay: 'Delay 1 day', split: 'Split', wait: 'Wait for purchase', holdout: 'Holdout 10%', exit: 'Exit' }[type];
}

export function newId(g: DraftGraph, type: NodeType): string {
  const ids = new Set(g.nodes.map((n) => n.id));
  for (let i = 1; ; i++) {
    const id = `${type}${i}`;
    if (!ids.has(id)) return id;
  }
}

export function makeNode(g: DraftGraph, type: NodeType, x: number, y: number): GNode {
  return { id: newId(g, type), type, title: defaultTitle(type), position: { x: Math.round(x), y: Math.round(y) }, config: defaultConfig(type) };
}

/** First output port of a node that has no edge yet (or null). */
export function freePort(g: DraftGraph, n: GNode): Port | null {
  return META[n.type].ports.find((p) => !g.edges.some((e) => e.from === n.id && e.port === p)) ?? null;
}

/** Why a connection from (from, port) to `to` cannot be drawn, or null when it can. */
export function connectProblem(g: DraftGraph, from: string, to: string): string | null {
  if (from === to) return 'A step cannot connect to itself.';
  const target = g.nodes.find((n) => n.id === to);
  if (!target) return 'Unknown step.';
  if (target.type === 'entry') return 'Entry steps have no input.';
  if (g.edges.some((e) => e.to === to && e.from !== from)) return `${target.title} already has an input.`;
  // a path to -> from would close a loop
  const seen = new Set<string>();
  const stack = [to];
  while (stack.length) {
    const id = stack.pop() as string;
    if (id === from) return 'That would make a loop.';
    if (seen.has(id)) continue;
    seen.add(id);
    for (const e of g.edges) if (e.from === id) stack.push(e.to);
  }
  return null;
}

export function connect(g: DraftGraph, from: string, port: Port, to: string): void {
  g.edges = g.edges.filter((e) => !(e.from === from && e.port === port)).concat({ from, port, to });
}

export function removeNode(g: DraftGraph, id: string): void {
  g.nodes = g.nodes.filter((n) => n.id !== id);
  g.edges = g.edges.filter((e) => e.from !== id && e.to !== id);
}

export function edgeKey(e: GEdge): string {
  return `${e.from}:${e.port}`;
}

/** Short rule summary for the node subtitle (formatting only). */
export function subtitle(n: GNode, names: { segment: (id: number) => string | undefined; template: (id: number) => string | undefined }): string {
  const c = n.config;
  switch (n.type) {
    case 'entry': {
      const seg = c.segment_id != null ? names.segment(c.segment_id) : undefined;
      if (seg) return `segment ${seg}`;
      return c.trigger_event ? `on ${c.trigger_event}` : 'no rule yet';
    }
    case 'message': return c.template_id != null ? (names.template(c.template_id) ?? `template #${c.template_id}`) : 'no template';
    case 'delay': return `wait ${c.amount ?? '?'} ${c.unit ?? ''}`;
    case 'split': return `${c.rule?.conditions.length ?? 0} rule${c.rule?.conditions.length === 1 ? '' : 's'}, 2 branches`;
    case 'wait': return c.timeout ? `timeout ${c.timeout.amount} ${c.timeout.unit.slice(0, 1)}` : 'no timeout';
    case 'holdout': return `random, seed ${c.seed ?? 0}`;
    case 'exit': return '';
  }
}

/** Nodes in flow order: left to right, then top to bottom (Tab order on the canvas). */
export function flowOrder(nodes: GNode[]): GNode[] {
  return [...nodes].sort((a, b) => a.position.x - b.position.x || a.position.y - b.position.y);
}

/** Welcome-series starter graph; template ids come from GET /templates. */
export function starterGraph(templateIds: number[]): DraftGraph {
  const t1 = templateIds[0] ?? null;
  const t2 = templateIds[1] ?? t1;
  return {
    goal: { event: 'purchase', within_days: 7 },
    nodes: [
      { id: 'entry1', type: 'entry', title: 'Signed up', position: { x: 40, y: 160 }, config: { segment_id: null, trigger_event: 'signup', re_entry: 'never' } },
      { id: 'holdout1', type: 'holdout', title: 'Holdout 10%', position: { x: 240, y: 160 }, config: { percent: 10, seed: 7 } },
      { id: 'message1', type: 'message', title: 'Email: Welcome', position: { x: 440, y: 80 }, config: { template_id: t1 } },
      { id: 'wait1', type: 'wait', title: 'Wait for purchase', position: { x: 640, y: 80 }, config: { event: 'purchase', timeout: { amount: 3, unit: 'days' }, event_label: 'bought', timeout_label: 'timeout' } },
      { id: 'exit1', type: 'exit', title: 'Exit: converted', position: { x: 860, y: 0 }, config: { reason: 'converted' } },
      { id: 'message2', type: 'message', title: 'Email: Nudge', position: { x: 860, y: 160 }, config: { template_id: t2 } },
      { id: 'exit2', type: 'exit', title: 'Exit: nudged', position: { x: 1060, y: 160 }, config: { reason: 'nudged' } },
      { id: 'exit3', type: 'exit', title: 'Exit: held out', position: { x: 440, y: 280 }, config: { reason: 'held_out' } },
    ],
    edges: [
      { from: 'entry1', port: 'out', to: 'holdout1' },
      { from: 'holdout1', port: 'treat', to: 'message1' },
      { from: 'holdout1', port: 'held', to: 'exit3' },
      { from: 'message1', port: 'out', to: 'wait1' },
      { from: 'wait1', port: 'event', to: 'exit1' },
      { from: 'wait1', port: 'timeout', to: 'message2' },
      { from: 'message2', port: 'out', to: 'exit2' },
    ],
  };
}
