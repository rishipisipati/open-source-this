<script lang="ts">
  // The journey canvas: nodes, ports, flow edges with live counts, pan/zoom, drag and connect.
  // Counts and validation are props from the API; this component only draws them.
  import type { Port, SimulationResult } from '../api/types';
  import { int, percent } from '../format';
  import type { Editor } from './editor.svelte';
  import { META, NODE_H, NODE_W, type GEdge, type GNode, connectProblem, edgeKey, flowOrder, portLabel, portY, subtitle } from './graph';
  import NodeIcon, { NODE_FG } from './NodeIcon.svelte';

  let {
    ed,
    sim,
    issues,
    dim = false,
    loading = false,
    names,
    onedit,
    onstatus,
    empty,
  }: {
    ed: Editor;
    sim: SimulationResult | null;
    issues: Map<string, string[]>;
    dim?: boolean;
    loading?: boolean;
    names: { segment: (id: number) => string | undefined; template: (id: number) => string | undefined };
    onedit: (id: string) => void;
    onstatus: (msg: string) => void;
    empty?: import('svelte').Snippet;
  } = $props();

  let root: HTMLDivElement | null = $state(null);
  let w = $state(800);
  let h = $state(600);
  let spaceDown = $state(false);
  let panning = $state(false);
  let connecting = $state<{ from: string; port: Port; x: number; y: number; target: string | null; problem: string | null } | null>(null);
  let draggingId = $state<string | null>(null);

  $effect(() => {
    ed.viewport = { w, h };
  });

  const nodeStats = $derived(new Map((sim?.nodes ?? []).map((n) => [n.node_id, n])));
  const edgeStats = $derived(new Map((sim?.edges ?? []).map((e) => [edgeKey(e), e])));
  const entered = $derived(sim?.totals.entered ?? 0);
  const ordered = $derived(flowOrder(ed.graph.nodes));
  const byId = $derived(new Map(ed.graph.nodes.map((n) => [n.id, n])));

  function toWorld(cx: number, cy: number) {
    const r = root?.getBoundingClientRect();
    const { x, y, k } = ed.view;
    return { x: (cx - (r?.left ?? 0) - x) / k, y: (cy - (r?.top ?? 0) - y) / k };
  }

  function edgePath(e: GEdge): { d: string; mx: number; my: number } | null {
    const a = byId.get(e.from);
    const b = byId.get(e.to);
    if (!a || !b) return null;
    const x1 = a.position.x + NODE_W;
    const y1 = a.position.y + portY(a, e.port);
    const x2 = b.position.x;
    const y2 = b.position.y + portY(b, 'in');
    const c = Math.max(40, Math.abs(x2 - x1) / 2);
    return { d: `M${x1},${y1} C${x1 + c},${y1} ${x2 - c},${y2} ${x2},${y2}`, mx: (x1 + x2) / 2, my: (y1 + y2) / 2 };
  }

  function width(count: number): number {
    if (!entered) return 2;
    return Math.max(2, Math.min(24, 2 + 22 * Math.sqrt(count / entered)));
  }

  // ---- pointer gestures -------------------------------------------------------------------
  function onRootDown(e: PointerEvent) {
    const t = e.target as Element;
    if (t.closest('[data-node],[data-edge],[data-chrome]')) return;
    if (e.button !== 0 && e.button !== 1) return;
    e.preventDefault();
    root?.focus({ preventScroll: true });
    const sx = e.clientX;
    const sy = e.clientY;
    const start = { ...ed.view };
    let moved = false;
    panning = true;
    const move = (m: PointerEvent) => {
      if (Math.abs(m.clientX - sx) + Math.abs(m.clientY - sy) > 3) moved = true;
      ed.view = { ...start, x: start.x + m.clientX - sx, y: start.y + m.clientY - sy };
    };
    const up = () => {
      panning = false;
      if (!moved) ed.selection = null;
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  }

  function onNodeDown(e: PointerEvent, n: GNode) {
    if (e.button !== 0 || (e.target as Element).closest('[data-port]')) return;
    ed.selection = { kind: 'node', id: n.id };
    if (spaceDown || ed.readOnly) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).focus({ preventScroll: true });
    const sx = e.clientX;
    const sy = e.clientY;
    const ox = n.position.x;
    const oy = n.position.y;
    let moved = false;
    ed.beginMove();
    const move = (m: PointerEvent) => {
      const dx = (m.clientX - sx) / ed.view.k;
      const dy = (m.clientY - sy) / ed.view.k;
      if (!moved && Math.abs(dx) + Math.abs(dy) < 3) return;
      moved = true;
      draggingId = n.id;
      const live = ed.node(n.id);
      if (live) live.position = { x: Math.round(ox + dx), y: Math.round(oy + dy) };
    };
    const up = () => {
      draggingId = null;
      ed.commitMove(moved);
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  }

  function onPortDown(e: PointerEvent, n: GNode, port: Port) {
    if (e.button !== 0 || ed.readOnly) return;
    e.preventDefault();
    e.stopPropagation();
    const p = toWorld(e.clientX, e.clientY);
    connecting = { from: n.id, port, x: p.x, y: p.y, target: null, problem: null };
    const move = (m: PointerEvent) => {
      if (!connecting) return;
      const q = toWorld(m.clientX, m.clientY);
      const el = document.elementFromPoint(m.clientX, m.clientY)?.closest('[data-node]') as HTMLElement | null;
      const target = el?.dataset.node ?? null;
      const problem = target && target !== n.id ? connectProblem(ed.graph, n.id, target) : null;
      if (problem && problem !== connecting.problem) onstatus(problem);
      connecting = { ...connecting, x: q.x, y: q.y, target: target !== n.id ? target : null, problem };
    };
    const up = () => {
      const c = connecting;
      connecting = null;
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      if (c?.target) {
        const err = ed.tryConnect(c.from, c.port, c.target);
        onstatus(err ?? `Connected ${byId.get(c.from)?.title} (${c.port}) to ${byId.get(c.target)?.title}.`);
      }
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  }

  function onwheel(e: WheelEvent) {
    e.preventDefault();
    const r = root?.getBoundingClientRect();
    if (e.ctrlKey || e.metaKey || Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      ed.zoomAt(e.deltaY < 0 ? 1.1 : 1 / 1.1, e.clientX - (r?.left ?? 0), e.clientY - (r?.top ?? 0));
    } else {
      ed.view = { ...ed.view, x: ed.view.x - e.deltaX, y: ed.view.y - e.deltaY };
    }
  }

  function ondragover(e: DragEvent) {
    if (e.dataTransfer?.types.includes('application/x-switchyard-step')) {
      e.preventDefault();
      e.dataTransfer.dropEffect = 'copy';
    }
  }
  function ondrop(e: DragEvent) {
    const type = e.dataTransfer?.getData('application/x-switchyard-step');
    if (!type || !(type in META)) return;
    e.preventDefault();
    const p = toWorld(e.clientX, e.clientY);
    const n = ed.add(type as GNode['type'], { x: p.x - NODE_W / 2, y: p.y - NODE_H / 2 });
    if (n) onstatus(`Added ${n.title}.`);
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === ' ' && !(e.target as HTMLElement).closest('input,textarea,select,button')) {
      spaceDown = e.type === 'keydown';
      if (spaceDown) e.preventDefault();
    }
  }

  function footer(n: GNode): string | null {
    const s = nodeStats.get(n.id);
    if (!s) return null;
    if (n.type === 'message') return `sent ${int(s.sent)} · supp. ${int(s.suppressed)}`;
    if (n.type === 'exit') return `${int(s.entered)} profiles`;
    if (n.type === 'entry') return `${int(s.entered)} entered`;
    return null;
  }
  function nodeLabel(n: GNode): string {
    const s = nodeStats.get(n.id);
    const bad = issues.get(n.id);
    return [
      `${META[n.type].label} step: ${n.title}`,
      s ? `${int(s.entered)} entered` : '',
      n.type === 'message' && s ? `${int(s.sent)} sent, ${int(s.suppressed)} suppressed` : '',
      bad ? `Problem: ${bad.join('; ')}` : '',
    ].filter(Boolean).join('. ');
  }

  // ---- minimap ------------------------------------------------------------------------------
  const MW = 140;
  const MH = 84;
  const bounds = $derived.by(() => {
    const ns = ed.graph.nodes;
    if (!ns.length) return null;
    const x0 = Math.min(...ns.map((n) => n.position.x)) - 40;
    const y0 = Math.min(...ns.map((n) => n.position.y)) - 40;
    const x1 = Math.max(...ns.map((n) => n.position.x + NODE_W)) + 40;
    const y1 = Math.max(...ns.map((n) => n.position.y + NODE_H)) + 40;
    const s = Math.min(MW / (x1 - x0), MH / (y1 - y0));
    return { x0, y0, s };
  });
  function minimapClick(e: MouseEvent) {
    if (!bounds) return;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const wx = (e.clientX - r.left) / bounds.s + bounds.x0;
    const wy = (e.clientY - r.top) / bounds.s + bounds.y0;
    ed.view = { ...ed.view, x: w / 2 - wx * ed.view.k, y: h / 2 - wy * ed.view.k };
  }
</script>

<svelte:window onkeydown={onkey} onkeyup={onkey} />

<div
  bind:this={root}
  bind:clientWidth={w}
  bind:clientHeight={h}
  class="canvas relative min-h-0 flex-1 overflow-hidden bg-canvas-bg outline-none {spaceDown || panning ? 'cursor-grab' : ''} {connecting?.problem ? 'cursor-not-allowed' : ''}"
  style="--dx:{ed.view.x}px;--dy:{ed.view.y}px;--gs:{20 * ed.view.k}px"
  role="application"
  aria-label="Journey canvas"
  aria-roledescription="journey canvas"
  aria-describedby="canvas-help"
  tabindex="-1"
  onpointerdown={onRootDown}
  {onwheel}
  {ondragover}
  {ondrop}
>
  <p id="canvas-help" class="sr-only">Tab moves between steps in flow order. Enter edits, Delete removes, arrows nudge, C connects, A adds a step, L switches to the list view.</p>
  <p class="pointer-events-none absolute left-4 top-3 text-xs text-ink-3" data-chrome>
    {#if sim}Showing: entered counts and branch share{sim.meta ? `, ${(Date.parse(sim.meta.window_to) - Date.parse(sim.meta.window_from)) / 86_400_000 >= 13 ? 'last 14 days' : 'simulated'}` : ''}{:else}&nbsp;{/if}
  </p>

  <div class="absolute left-0 top-0 origin-top-left" style="transform: translate({ed.view.x}px, {ed.view.y}px) scale({ed.view.k})">
    <svg class="pointer-events-none absolute left-0 top-0 overflow-visible" width="1" height="1" aria-hidden="true">
      {#each ed.graph.edges as e (edgeKey(e))}
        {@const p = edgePath(e)}
        {@const st = edgeStats.get(edgeKey(e))}
        {@const sel = ed.selection?.kind === 'edge' && ed.selection.from === e.from && ed.selection.port === e.port}
        {#if p}
          {@const live = !!st && st.count > 0 && !loading}
          <g class={dim ? 'opacity-50' : ''}>
            {#if live && st}
              <path d={p.d} fill="none" class="flow-under stroke-flow-soft" style="stroke-width:{width(st.count)}px" stroke-linecap="round" />
              <path d={p.d} fill="none" class="stroke-flow {dim || draggingId ? '' : 'flow-dash'}" stroke-width="1.5" stroke-dasharray="5 7" />
            {:else}
              <path d={p.d} fill="none" class={sim && !loading ? 'stroke-edge-idle' : 'stroke-edge'} stroke-width="1.5" />
            {/if}
            {#if sel}<path d={p.d} fill="none" class="stroke-focus" stroke-width="2" />{/if}
            <path
              d={p.d}
              fill="none"
              stroke="transparent"
              stroke-width="14"
              class="pointer-events-auto cursor-pointer"
              data-edge
              role="presentation"
              onpointerdown={(ev) => {
                ev.stopPropagation();
                ed.selection = { kind: 'edge', from: e.from, port: e.port };
                root?.focus({ preventScroll: true });
              }}
            />
            {#if live && st}
              {@const multi = META[byId.get(e.from)?.type ?? 'entry'].ports.length > 1}
              {@const label = `${int(st.count)}${multi ? `  ${percent(st.share)}` : ''}`}
              {@const pw = label.length * 6.4 + 14}
              <g transform="translate({p.mx - pw / 2},{p.my - 10})" data-testid="edge-pill">
                <rect width={pw} height="20" rx="10" class="fill-surface stroke-line-strong" stroke-width="1" />
                <text x="7" y="13.5" class="num fill-ink" font-size="10.5">{int(st.count)}{#if multi}<tspan class="fill-ink-3" dx="5">{percent(st.share)}</tspan>{/if}</text>
              </g>
            {/if}
          </g>
        {/if}
      {/each}
      {#if connecting}
        {@const a = byId.get(connecting.from)}
        {#if a}
          {@const x1 = a.position.x + NODE_W}
          {@const y1 = a.position.y + portY(a, connecting.port)}
          <path d="M{x1},{y1} C{x1 + 60},{y1} {connecting.x - 60},{connecting.y} {connecting.x},{connecting.y}" fill="none" class={connecting.problem ? 'stroke-danger' : 'stroke-accent'} stroke-width="1.5" stroke-dasharray="4 4" />
        {/if}
      {/if}
    </svg>

    {#each ordered as n (n.id)}
      {@const s = nodeStats.get(n.id)}
      {@const bad = issues.get(n.id)}
      {@const sel = ed.selection?.kind === 'node' && ed.selection.id === n.id}
      {@const zero = !!sim && !loading && (!s || s.entered === 0)}
      {@const f = footer(n)}
      {@const target = connecting?.target === n.id}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div
        class="node absolute flex flex-col rounded-node border bg-surface px-3 py-2 text-left
          {bad ? 'border-danger' : 'border-line-strong'}
          {draggingId === n.id ? 'z-10 opacity-95 shadow-[var(--shadow-2)]' : 'shadow-[var(--shadow-1)]'}
          {sel ? 'outline-2 outline-offset-2 outline-focus' : ''}
          {target && !connecting?.problem ? 'ring-3 ring-accent' : ''}
          {dim ? 'opacity-70' : ''}"
        style="left:{n.position.x}px;top:{n.position.y}px;width:{NODE_W}px;height:{NODE_H}px"
        role="group"
        tabindex="0"
        aria-label={nodeLabel(n)}
        aria-current={sel ? 'true' : undefined}
        data-node={n.id}
        onpointerdown={(e) => onNodeDown(e, n)}
        onfocus={() => (ed.selection = { kind: 'node', id: n.id })}
        ondblclick={() => onedit(n.id)}
      >
        <span class="flex items-center gap-1.5">
          <NodeIcon type={n.type} />
          <span class="text-[10px] font-[650] uppercase tracking-[.07em] {zero ? 'text-ink-3' : NODE_FG[n.type]}">{META[n.type].label === 'Wait for event' ? 'Wait' : META[n.type].label}</span>
        </span>
        <span class="relative mt-1 truncate {bad ? 'pr-5' : 'pr-0'} text-[12.5px] font-semibold {zero ? 'text-ink-3' : 'text-ink'}">{n.title}</span>
        <span class="truncate {META[n.type].ports.length > 1 ? 'pr-10' : 'pr-1'} text-2xs text-ink-3">{subtitle(n, names)}</span>
        {#if bad}
          <svg class="absolute right-1.5 top-1.5 text-danger" width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="7" fill="currentColor" /><path d="M8 4.5v4.2M8 11v.5" stroke="var(--u-surface)" stroke-width="1.8" stroke-linecap="round" />
          </svg>
        {/if}
        {#if n.type !== 'entry'}
          <span class="port absolute -left-[5px] h-2.5 w-2.5 rounded-full border border-edge bg-surface" style="top:{portY(n, 'in') - 5}px" aria-hidden="true"></span>
        {/if}
        {#each META[n.type].ports as p (p)}
          {@const lbl = portLabel(n, p)}
          {#if lbl}<span class="pointer-events-none absolute right-3 bg-surface pl-1 text-[9.5px] text-ink-2" style="top:{portY(n, p) - 7}px">{lbl}</span>{/if}
          <span
            class="absolute -right-[12px] grid h-6 w-6 cursor-crosshair place-items-center {ed.readOnly ? 'pointer-events-none' : ''}"
            style="top:{portY(n, p) - 12}px"
            data-port={p}
            aria-hidden="true"
            onpointerdown={(e) => onPortDown(e, n, p)}
          ><span class="h-2.5 w-2.5 rounded-full bg-flow"></span></span>
        {/each}
        {#if f && !loading}
          <span class="num pointer-events-none absolute left-0 right-0 top-[calc(100%+6px)] text-center text-[10.5px] {zero ? 'text-ink-3' : 'text-ink-2'}">{f}</span>
        {/if}
      </div>
    {/each}
  </div>

  {#if ed.graph.nodes.length === 0 && empty}
    <div class="absolute inset-0 grid place-items-center" data-chrome>{@render empty()}</div>
  {/if}

  <div class="absolute bottom-3 left-3 rounded-md border border-line bg-surface px-2.5 py-1 text-xs text-ink-2 shadow-[var(--shadow-1)]" data-chrome>
    <span class="num">{Math.round(ed.view.k * 100)}%</span>&nbsp;· F fit · Space + drag pans
  </div>

  {#if bounds}
    <button
      type="button"
      class="absolute bottom-3 right-3 rounded-md border border-line bg-surface p-0 shadow-[var(--shadow-1)]"
      style="width:{MW + 2}px;height:{MH + 2}px"
      aria-label="Minimap: click to pan"
      data-chrome
      onclick={minimapClick}
    >
      <svg width={MW} height={MH} aria-hidden="true">
        {#each ed.graph.nodes as n (n.id)}
          <rect x={(n.position.x - bounds.x0) * bounds.s} y={(n.position.y - bounds.y0) * bounds.s} width={NODE_W * bounds.s} height={NODE_H * bounds.s} rx="2" class="fill-flow-soft stroke-flow" stroke-width="0.75" />
        {/each}
        <rect
          x={(-ed.view.x / ed.view.k - bounds.x0) * bounds.s}
          y={(-ed.view.y / ed.view.k - bounds.y0) * bounds.s}
          width={(w / ed.view.k) * bounds.s}
          height={(h / ed.view.k) * bounds.s}
          fill="none"
          class="stroke-accent"
          stroke-width="1.25"
        />
      </svg>
    </button>
  {/if}
</div>

<style>
  .canvas {
    background-image: radial-gradient(var(--u-canvas-dot) 1px, transparent 1.2px);
    background-size: var(--gs) var(--gs);
    background-position: var(--dx) var(--dy);
  }
  .flow-under {
    transition: stroke-width var(--duration-flow) var(--ease-out-quick);
  }
  .flow-dash {
    animation: flow 1.2s linear infinite;
  }
  @keyframes flow {
    to {
      stroke-dashoffset: -24;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .flow-dash {
      animation: none;
    }
  }
</style>
