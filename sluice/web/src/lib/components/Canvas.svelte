<script lang="ts">
  import { bounds, edgePath, inPort, outPort, type Pt } from '../geometry';
  import { KIND_META, studio } from '../studio.svelte';
  import type { NodeKind } from '../types';
  import Icon from './Icon.svelte';
  import NodeCard from './NodeCard.svelte';

  let el = $state<HTMLDivElement>();
  let W = $state(0);
  let H = $state(0);

  type Drag =
    | { type: 'node'; id: string; dx: number; dy: number; moved: boolean }
    | { type: 'pan'; sx: number; sy: number; vx: number; vy: number }
    | { type: 'link'; from: string; to: Pt; over: string | null }
    | null;
  let drag = $state<Drag>(null);
  let spaceDown = $state(false);
  let dropHover = $state(false);

  const p = $derived(studio.active);
  const v = $derived(studio.view);
  const issueNodes = $derived(new Set(studio.issues.map((i) => i.nodeId).filter(Boolean)));
  const issueEdges = $derived(new Set(studio.issues.map((i) => i.edgeId).filter(Boolean)));
  const errors = $derived(studio.issues.filter((i) => i.level === 'error').length);
  const warnings = $derived(studio.issues.length - errors);

  const edges = $derived(
    p.edges.flatMap((e) => {
      const a = p.nodes.find((n) => n.id === e.from);
      const b = p.nodes.find((n) => n.id === e.to);
      if (!a || !b) return [];
      const fromDecision = a.kind === 'decision';
      const { d, mid } = edgePath(outPort(a), inPort(b));
      const text = fromDecision ? e.label || (e.isDefault ? 'otherwise' : e.condition || '—') : e.label;
      return [{ e, d, mid, text, fromDecision }];
    })
  );
  const lastEdge = $derived(studio.trailEdges.at(-1));

  function toWorld(cx: number, cy: number): Pt {
    const r = el!.getBoundingClientRect();
    return { x: (cx - r.left - v.x) / v.zoom, y: (cy - r.top - v.y) / v.zoom };
  }

  function fit() {
    if (!W || !H) return;
    const b = bounds(p);
    const pad = W < 640 ? 24 : 48;
    const zoom = Math.max(0.2, Math.min(1.05, (W - pad * 2) / b.w, (H - pad * 2) / b.h));
    studio.view = { zoom, x: (W - b.w * zoom) / 2 - b.x * zoom, y: (H - b.h * zoom) / 2 - b.y * zoom };
  }
  function zoomAt(factor: number, cx = W / 2, cy = H / 2) {
    const zoom = Math.min(2.2, Math.max(0.2, v.zoom * factor));
    const k = zoom / v.zoom;
    studio.view = { zoom, x: cx - (cx - v.x) * k, y: cy - (cy - v.y) * k };
  }

  let fittedFor = -1;
  $effect(() => {
    const req = studio.fitRequested;
    if (W > 0 && H > 0 && req !== fittedFor) {
      fittedFor = req;
      queueMicrotask(fit);
    }
  });

  function onBgDown(e: PointerEvent) {
    if (e.button !== 0 && e.button !== 1) return;
    const target = e.target as HTMLElement;
    if (target.closest('[data-node-id],[data-edge-id],[data-ui]')) return;
    drag = { type: 'pan', sx: e.clientX, sy: e.clientY, vx: v.x, vy: v.y };
    if (!spaceDown) studio.selection = null;
  }
  function onNodeDown(e: PointerEvent, id: string) {
    if (e.button !== 0) return;
    e.stopPropagation();
    (e.currentTarget as HTMLElement).focus({ preventScroll: true });
    studio.selection = { type: 'node', id };
    if (spaceDown) {
      drag = { type: 'pan', sx: e.clientX, sy: e.clientY, vx: v.x, vy: v.y };
      return;
    }
    const n = p.nodes.find((x) => x.id === id)!;
    const w = toWorld(e.clientX, e.clientY);
    drag = { type: 'node', id, dx: w.x - n.x, dy: w.y - n.y, moved: false };
  }
  function onPortDown(e: PointerEvent, id: string) {
    e.stopPropagation();
    e.preventDefault();
    drag = { type: 'link', from: id, to: toWorld(e.clientX, e.clientY), over: null };
  }
  function onMove(e: PointerEvent) {
    if (!drag) return;
    if (drag.type === 'pan') {
      studio.view = { ...v, x: drag.vx + e.clientX - drag.sx, y: drag.vy + e.clientY - drag.sy };
    } else if (drag.type === 'node') {
      const w = toWorld(e.clientX, e.clientY);
      const n = p.nodes.find((x) => x.id === (drag as { id: string }).id);
      if (!n) return;
      const nx = Math.round((w.x - drag.dx) / 10) * 10;
      const ny = Math.round((w.y - drag.dy) / 10) * 10;
      if (nx === n.x && ny === n.y) return;
      if (!drag.moved) {
        studio.checkpoint();
        drag.moved = true;
      }
      n.x = nx;
      n.y = ny;
    } else if (drag.type === 'link') {
      drag.to = toWorld(e.clientX, e.clientY);
      const hit = document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-node-id]') as HTMLElement | null;
      const id = hit?.dataset.nodeId ?? null;
      drag.over = id && id !== drag.from ? id : null;
    }
  }
  function onUp() {
    if (drag?.type === 'link' && drag.over) studio.connect(drag.from, drag.over);
    if (drag?.type === 'node' && drag.moved) studio.touch();
    drag = null;
  }
  function onWheel(e: WheelEvent) {
    e.preventDefault();
    const r = el!.getBoundingClientRect();
    if (e.ctrlKey || e.metaKey) zoomAt(Math.exp(-e.deltaY * 0.01), e.clientX - r.left, e.clientY - r.top);
    else studio.view = { ...v, x: v.x - e.deltaX, y: v.y - e.deltaY };
  }

  function onDrop(e: DragEvent) {
    e.preventDefault();
    dropHover = false;
    const kind = e.dataTransfer?.getData('application/x-sluice-kind') as NodeKind;
    if (!kind || !(kind in KIND_META)) return;
    const w = toWorld(e.clientX, e.clientY);
    studio.addNode(kind, w.x, w.y);
  }

  export function addAtCenter(kind: NodeKind) {
    const w = { x: (W / 2 - v.x) / v.zoom, y: (H / 2 - v.y) / v.zoom };
    const jitter = (p.nodes.length % 5) * 18;
    studio.addNode(kind, w.x + jitter, w.y + jitter);
  }

  function onKey(e: KeyboardEvent) {
    if (e.code === 'Space' && !(e.target as HTMLElement).closest('input,textarea,select,[contenteditable]')) {
      spaceDown = e.type === 'keydown';
    }
  }

  // minimap
  const MM = { w: 184, h: 112 };
  const mm = $derived.by(() => {
    const b = bounds(p);
    const pad = 60;
    const bx = b.x - pad,
      by = b.y - pad,
      bw = b.w + pad * 2,
      bh = b.h + pad * 2;
    const s = Math.min(MM.w / bw, MM.h / bh);
    const ox = (MM.w - bw * s) / 2,
      oy = (MM.h - bh * s) / 2;
    const map = (x: number, y: number) => ({ x: ox + (x - bx) * s, y: oy + (y - by) * s });
    const vp0 = map(-v.x / v.zoom, -v.y / v.zoom);
    return { s, map, vp: { x: vp0.x, y: vp0.y, w: (W / v.zoom) * s, h: (H / v.zoom) * s }, ox, oy, bx, by };
  });
  function onMinimap(e: MouseEvent) {
    const r = (e.currentTarget as SVGElement).getBoundingClientRect();
    const wx = (e.clientX - r.left - mm.ox) / mm.s + mm.bx;
    const wy = (e.clientY - r.top - mm.oy) / mm.s + mm.by;
    studio.view = { ...v, x: W / 2 - wx * v.zoom, y: H / 2 - wy * v.zoom };
  }
</script>

<svelte:window onpointermove={onMove} onpointerup={onUp} onkeydown={onKey} onkeyup={onKey} />

<div
  bind:this={el}
  bind:clientWidth={W}
  bind:clientHeight={H}
  class="canvas-bg relative h-full w-full overflow-hidden {drag?.type === 'pan' || spaceDown ? 'cursor-grabbing' : ''} {dropHover ? 'ring-2 ring-tide-400/40 ring-inset' : ''}"
  style="background-size: 100% 100%, {24 * v.zoom}px {24 * v.zoom}px; background-position: 0 0, {v.x}px {v.y}px;"
  role="application"
  aria-label="Process canvas"
  onpointerdown={onBgDown}
  onwheel={onWheel}
  ondragover={(e) => {
    e.preventDefault();
    dropHover = true;
  }}
  ondragleave={() => (dropHover = false)}
  ondrop={onDrop}
>
  <div class="absolute top-0 left-0 origin-top-left" style="transform: translate({v.x}px, {v.y}px) scale({v.zoom});">
    <svg class="pointer-events-none absolute top-0 left-0 overflow-visible" width="1" height="1" aria-hidden="true">
      <defs>
        <marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
          <path d="M0,1 L9,5 L0,9 z" fill="#3a4d72" />
        </marker>
        <marker id="arrow-hot" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
          <path d="M0,1 L9,5 L0,9 z" fill="#f5b84b" />
        </marker>
        <marker id="arrow-sel" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
          <path d="M0,1 L9,5 L0,9 z" fill="#5eead4" />
        </marker>
        <filter id="glow" x="-50%" y="-50%" width="200%" height="200%">
          <feGaussianBlur stdDeviation="3" />
        </filter>
      </defs>
      {#each edges as { e, d } (e.id)}
        {@const hot = studio.trailEdges.includes(e.id)}
        {@const sel = studio.selection?.type === 'edge' && studio.selection.id === e.id}
        {@const bad = issueEdges.has(e.id)}
        <path
          {d}
          data-edge-id={e.id}
          class="pointer-events-auto cursor-pointer"
          stroke="transparent"
          stroke-width="16"
          fill="none"
          role="presentation"
          onpointerdown={(ev) => {
            ev.stopPropagation();
            studio.selection = { type: 'edge', id: e.id };
          }}
        />
        {#if hot}<path {d} stroke="#f5b84b" stroke-width="6" fill="none" opacity="0.35" filter="url(#glow)" />{/if}
        <path
          {d}
          fill="none"
          stroke={sel ? '#5eead4' : hot ? '#f5b84b' : bad ? '#fb7185' : '#3a4d72'}
          stroke-width={sel || hot ? 2.4 : 1.8}
          class={hot && e.id === lastEdge ? 'edge-flow' : ''}
          stroke-dasharray={e.isDefault && !hot ? '5 5' : undefined}
          marker-end="url(#{sel ? 'arrow-sel' : hot ? 'arrow-hot' : 'arrow'})"
        />
      {/each}
      {#if lastEdge}
        {@const le = edges.find((x) => x.e.id === lastEdge)}
        {#if le}
          {#key `${lastEdge}-${studio.trailEdges.length}`}
            <circle r="6" fill="#fbd38d" filter="url(#glow)">
              <animateMotion dur="0.5s" fill="freeze" path={le.d} keyPoints="0;1" keyTimes="0;1" calcMode="spline" keySplines="0.4 0 0.2 1" />
            </circle>
            <circle r="3.5" fill="#fff7e6">
              <animateMotion dur="0.5s" fill="freeze" path={le.d} keyPoints="0;1" keyTimes="0;1" calcMode="spline" keySplines="0.4 0 0.2 1" />
            </circle>
          {/key}
        {/if}
      {/if}
      {#if drag?.type === 'link'}
        {@const src = p.nodes.find((n) => n.id === (drag as { from: string }).from)}
        {#if src}
          {@const target = drag.over ? p.nodes.find((n) => n.id === (drag as { over: string }).over) : undefined}
          <path
            d={edgePath(outPort(src), target ? inPort(target) : drag.to).d}
            stroke="#5eead4"
            stroke-width="2"
            stroke-dasharray="4 5"
            fill="none"
            marker-end="url(#arrow-sel)"
          />
        {/if}
      {/if}
    </svg>

    {#each edges as { e, mid, text, fromDecision } (e.id)}
      {#if text}
        {@const sel = studio.selection?.type === 'edge' && studio.selection.id === e.id}
        {@const hot = studio.trailEdges.includes(e.id)}
        <button
          type="button"
          data-edge-id={e.id}
          class="absolute max-w-[150px] -translate-x-1/2 -translate-y-1/2 truncate rounded-full border px-2 py-0.5 text-[11px] whitespace-nowrap shadow-md transition
            {sel ? 'border-tide-400 bg-ink-800 text-tide-300' : hot ? 'border-brass-400/70 bg-ink-850 text-brass-300' : 'border-ink-600 bg-ink-850 text-mist-300 hover:border-ink-500'}
            {fromDecision && !e.isDefault ? 'font-mono' : ''}"
          style="left:{mid.x}px; top:{mid.y}px"
          onpointerdown={(ev) => {
            ev.stopPropagation();
            studio.selection = { type: 'edge', id: e.id };
          }}
          title={e.condition ? `when ${e.condition}` : e.isDefault ? 'default branch' : ''}
        >
          {text}
        </button>
      {/if}
    {/each}

    {#each p.nodes as node (node.id)}
      <NodeCard
        {node}
        selected={studio.selection?.type === 'node' && studio.selection.id === node.id}
        visited={studio.trail.includes(node.id)}
        active={studio.activeNode === node.id}
        hasIssue={studio.mode === 'design' && issueNodes.has(node.id)}
        onpointerdown={(e) => onNodeDown(e, node.id)}
        onportdown={(e) => onPortDown(e, node.id)}
      />
    {/each}
    {#if drag?.type === 'link' && drag.over}
      {@const t = p.nodes.find((n) => n.id === (drag as { over: string }).over)}
      {#if t}
        <div
          class="pointer-events-none absolute rounded-2xl ring-2 ring-tide-400 ring-offset-4 ring-offset-transparent"
          style="left:{t.x}px; top:{t.y}px; width:{KIND_META[t.kind].w}px; height:{KIND_META[t.kind].h}px"
        ></div>
      {/if}
    {/if}
  </div>

  {#if studio.mode === 'design' && p.nodes.length <= 2}
    <div data-ui class="rise pointer-events-none absolute top-1/2 left-1/2 -translate-x-1/2 translate-y-16 text-center text-sm text-mist-400">
      Drag building blocks in from the left, then pull from a <span class="text-tide-300">●</span> port to connect them.
    </div>
  {/if}

  {#if studio.mode === 'simulate'}
    <div data-ui class="absolute top-3 left-1/2 flex -translate-x-1/2 items-center gap-2 rounded-full border border-brass-400/40 bg-ink-850/90 px-3 py-1 text-xs text-brass-300 shadow-lg backdrop-blur">
      <span class="size-1.5 rounded-full bg-brass-400"></span> Simulation — runs entirely in your browser, nothing is saved
    </div>
  {/if}

  <!-- bottom-left controls -->
  <div data-ui class="absolute bottom-3 left-3 flex items-center gap-2">
    <div class="flex items-center rounded-xl border border-ink-700 bg-ink-850/90 p-0.5 shadow-lg backdrop-blur">
      <button class="btn-ghost !px-1.5" aria-label="Zoom out" onclick={() => zoomAt(1 / 1.2)}><Icon name="zoomOut" /></button>
      <button class="w-12 font-mono text-[11px] text-mist-300 tabular-nums hover:text-mist-100" onclick={() => zoomAt(1 / v.zoom)} title="Reset to 100%">
        {Math.round(v.zoom * 100)}%
      </button>
      <button class="btn-ghost !px-1.5" aria-label="Zoom in" onclick={() => zoomAt(1.2)}><Icon name="zoomIn" /></button>
      <span class="mx-0.5 h-4 w-px bg-ink-700"></span>
      <button class="btn-ghost !px-1.5" aria-label="Fit to screen" title="Fit (F)" onclick={fit}><Icon name="fit" /></button>
    </div>
    {#if studio.mode === 'design'}
      <button
        class="flex items-center gap-1.5 rounded-xl border bg-ink-850/90 px-2.5 py-1.5 text-xs shadow-lg backdrop-blur transition
        {errors ? 'border-coral-400/50 text-coral-400' : warnings ? 'border-brass-400/40 text-brass-300' : 'border-tide-400/30 text-tide-300'}"
        onclick={() => (studio.selection = null)}
        title="Show validation results"
      >
        <Icon name={errors || warnings ? 'alert' : 'check'} size={14} />
        {#if errors || warnings}
          {errors} error{errors === 1 ? '' : 's'} · {warnings} warning{warnings === 1 ? '' : 's'}
        {:else}
          Ready to run
        {/if}
      </button>
    {/if}
  </div>

  <!-- minimap -->
  <button
    type="button"
    data-ui
    class="absolute right-3 bottom-3 hidden cursor-pointer overflow-hidden rounded-xl border border-ink-700 bg-ink-850/85 shadow-lg backdrop-blur md:block"
    onclick={onMinimap}
    aria-label="Minimap — click to jump"
  >
  <svg width={MM.w} height={MM.h} class="block" aria-hidden="true">
    {#each p.nodes as n (n.id)}
      {@const a = mm.map(n.x, n.y)}
      <rect
        x={a.x}
        y={a.y}
        width={Math.max(3, KIND_META[n.kind].w * mm.s)}
        height={Math.max(2, KIND_META[n.kind].h * mm.s)}
        rx="2"
        fill={studio.trail.includes(n.id) ? '#f5b84b' : studio.selection?.id === n.id ? '#5eead4' : '#3a4d72'}
      />
    {/each}
    <rect x={mm.vp.x} y={mm.vp.y} width={mm.vp.w} height={mm.vp.h} fill="rgba(94,234,212,.06)" stroke="#5eead4" stroke-opacity=".5" rx="3" />
  </svg>
  </button>
</div>
