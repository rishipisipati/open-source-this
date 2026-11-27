// Canvas editor state: the draft graph, undo/redo history, selection and viewport.
import type { NodeType, Port } from '../api/types';
import {
  type DraftGraph, type GEdge, type GNode, NODE_H, NODE_W,
  connect as connectEdge, connectProblem, freePort, makeNode, removeNode,
} from './graph';

export type Selection = { kind: 'node'; id: string } | { kind: 'edge'; from: string; port: Port } | null;

const HISTORY = 100;

export class Editor {
  graph = $state<DraftGraph>({ goal: null, nodes: [], edges: [] });
  selection = $state<Selection>(null);
  view = $state({ x: 40, y: 40, k: 1 });
  readOnly = $state(false);
  /** Template id new Message steps start with (the contract requires one). */
  defaultTemplateId: number | null = null;
  /** Bumps on every content change (drives autosave + simulation). */
  version = $state(0);
  /** Bumps when the graph is replaced wholesale (load, undo, redo): forms re-read it. */
  external = $state(0);
  private past: string[] = $state([]);
  private future: string[] = $state([]);
  private lastKey = '';
  private lastAt = 0;

  canUndo = $derived(this.past.length > 0);
  canRedo = $derived(this.future.length > 0);
  selectedNode = $derived(this.selection?.kind === 'node' ? (this.graph.nodes.find((n) => n.id === (this.selection as { id: string }).id) ?? null) : null);

  load(g: DraftGraph): void {
    this.graph = g;
    this.past = [];
    this.future = [];
    this.selection = null;
    this.external++;
  }

  private snap(): string {
    return JSON.stringify($state.snapshot(this.graph));
  }

  /**
   * Apply a change as one undo step. Calls with the same `coalesce` key within 700 ms merge
   * into one step (typing in the drawer, nudging with arrows).
   */
  change(fn: (g: DraftGraph) => void, coalesce = ''): void {
    if (this.readOnly) return;
    const now = Date.now();
    const merge = coalesce !== '' && coalesce === this.lastKey && now - this.lastAt < 700;
    if (!merge) {
      this.past = [...this.past.slice(-HISTORY + 1), this.snap()];
      this.future = [];
    }
    this.lastKey = coalesce;
    this.lastAt = now;
    fn(this.graph);
    this.version++;
  }

  /** Record the state before a drag started; call commitMove when it ends. */
  private dragStart: string | null = null;
  beginMove(): void {
    this.dragStart = this.snap();
  }
  commitMove(moved: boolean): void {
    if (moved && this.dragStart) {
      this.past = [...this.past.slice(-HISTORY + 1), this.dragStart];
      this.future = [];
      this.lastKey = '';
      this.version++;
    }
    this.dragStart = null;
  }

  undo(): void {
    const prev = this.past.at(-1);
    if (prev == null || this.readOnly) return;
    this.future = [...this.future, this.snap()];
    this.past = this.past.slice(0, -1);
    this.graph = JSON.parse(prev) as DraftGraph;
    this.external++;
    this.lastKey = '';
    this.fixSelection();
    this.version++;
  }
  redo(): void {
    const next = this.future.at(-1);
    if (next == null || this.readOnly) return;
    this.past = [...this.past, this.snap()];
    this.future = this.future.slice(0, -1);
    this.graph = JSON.parse(next) as DraftGraph;
    this.external++;
    this.lastKey = '';
    this.fixSelection();
    this.version++;
  }
  private fixSelection() {
    const s = this.selection;
    if (s?.kind === 'node' && !this.graph.nodes.some((n) => n.id === s.id)) this.selection = null;
    if (s?.kind === 'edge' && !this.graph.edges.some((e) => e.from === s.from && e.port === s.port)) this.selection = null;
  }

  node(id: string): GNode | undefined {
    return this.graph.nodes.find((n) => n.id === id);
  }

  /** Add a node; when `after` is given, connect its first free output to the new node. */
  add(type: NodeType, at?: { x: number; y: number }, after?: string): GNode | null {
    if (this.readOnly) return null;
    let made: GNode | null = null;
    this.change((g) => {
      const src = after ? g.nodes.find((n) => n.id === after) : undefined;
      const port = src ? freePort(g, src) : null;
      let pos = at ?? this.center();
      if (src && !at) {
        const idx = port ? Math.max(0, (['yes', 'event', 'treat', 'out'].includes(port) ? 0 : 1)) : 0;
        pos = { x: src.position.x + NODE_W + 60, y: src.position.y + idx * (NODE_H + 40) };
      }
      const n = makeNode(g, type, pos.x, pos.y);
      if (type === 'message') n.config.template_id = this.defaultTemplateId;
      g.nodes = [...g.nodes, n];
      if (src && port && type !== 'entry') connectEdge(g, src.id, port, n.id);
      made = n;
    });
    if (made) this.selection = { kind: 'node', id: (made as GNode).id };
    return made;
  }

  /** World coordinates of the viewport centre (for click-to-add). */
  viewport = { w: 800, h: 600 };
  center(): { x: number; y: number } {
    const { x, y, k } = this.view;
    return { x: (this.viewport.w / 2 - x) / k - NODE_W / 2, y: (this.viewport.h / 2 - y) / k - NODE_H / 2 };
  }

  tryConnect(from: string, port: Port, to: string): string | null {
    const problem = connectProblem(this.graph, from, to);
    if (problem) return problem;
    this.change((g) => connectEdge(g, from, port, to));
    return null;
  }

  disconnect(from: string, port: Port): void {
    this.change((g) => {
      g.edges = g.edges.filter((e) => !(e.from === from && e.port === port));
    });
  }

  deleteSelection(): void {
    const s = this.selection;
    if (!s || this.readOnly) return;
    if (s.kind === 'node') this.change((g) => removeNode(g, s.id));
    else this.disconnect(s.from, s.port);
    this.selection = null;
  }

  nudge(id: string, dx: number, dy: number): void {
    this.change((g) => {
      const n = g.nodes.find((x) => x.id === id);
      if (n) n.position = { x: n.position.x + dx, y: n.position.y + dy };
    }, `nudge:${id}`);
  }

  fit(): void {
    const ns = this.graph.nodes;
    if (!ns.length) {
      this.view = { x: 40, y: 40, k: 1 };
      return;
    }
    const minX = Math.min(...ns.map((n) => n.position.x));
    const minY = Math.min(...ns.map((n) => n.position.y));
    const maxX = Math.max(...ns.map((n) => n.position.x + NODE_W));
    const maxY = Math.max(...ns.map((n) => n.position.y + NODE_H + 24));
    const pad = 28;
    const k = Math.max(0.3, Math.min(1.25, (this.viewport.w - pad * 2) / (maxX - minX), (this.viewport.h - pad * 2) / (maxY - minY)));
    this.view = { k, x: (this.viewport.w - (maxX - minX) * k) / 2 - minX * k, y: (this.viewport.h - (maxY - minY) * k) / 2 - minY * k };
  }

  zoomAt(factor: number, cx: number, cy: number): void {
    const { x, y, k } = this.view;
    const nk = Math.max(0.3, Math.min(2, k * factor));
    this.view = { k: nk, x: cx - ((cx - x) / k) * nk, y: cy - ((cy - y) / k) * nk };
  }

  edgesFrom(id: string): GEdge[] {
    return this.graph.edges.filter((e) => e.from === id);
  }
}
