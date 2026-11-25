<script lang="ts">
  // Telestration editor: paused frame of the clip + SVG overlay (1000 x 562), tools, colours, widths.
  import type { PlaylistItem, Shape, ShapeColor, Telestration } from '../api/types';
  import { Transport } from '../transport.svelte';
  import { tc } from '../time';
  import Modal from '../components/Modal.svelte';
  import Button from '../components/Button.svelte';
  import Input from '../components/Input.svelte';
  import Player from './Player.svelte';
  import TeleShapes from './TeleShapes.svelte';

  let { item, onclose, onsave }: { item: PlaylistItem; onclose: () => void; onsave: (t: Telestration | null) => Promise<void> } = $props();

  type Tool = 'select' | 'arrow' | 'line' | 'circle' | 'text' | 'pen' | 'erase';
  const TOOLS: { v: Tool; label: string; key: string }[] = [
    { v: 'select', label: 'Select', key: 'V' }, { v: 'arrow', label: 'Arrow', key: 'A' }, { v: 'line', label: 'Line', key: 'L' },
    { v: 'circle', label: 'Circle', key: 'C' }, { v: 'text', label: 'Text', key: 'T' }, { v: 'pen', label: 'Freehand pen', key: 'P' }, { v: 'erase', label: 'Eraser', key: 'Del' },
  ];
  const COLORS: { v: ShapeColor; label: string; css: string }[] = [
    { v: 'white', label: 'White', css: 'var(--u-pitch-ball)' }, { v: 'playhead', label: 'Red', css: 'var(--u-playhead)' },
    { v: 'code-4', label: 'Yellow', css: 'var(--u-code-4)' }, { v: 'code-3', label: 'Green', css: 'var(--u-code-3)' },
    { v: 'code-1', label: 'Blue', css: 'var(--u-code-1)' }, { v: 'black', label: 'Black', css: 'var(--u-code-ink)' },
  ];
  // svelte-ignore state_referenced_locally (initial values from the clip being edited)
  const initial = item.telestration;
  const transport = new Transport();
  // svelte-ignore state_referenced_locally
  transport.seek(initial?.at_ms ?? Math.round((item.start_ms + item.end_ms) / 2));
  let shapes = $state<Shape[]>($state.snapshot(initial?.shapes ?? []) as Shape[]);
  let past = $state<Shape[][]>([]);
  let future = $state<Shape[][]>([]);
  let tool = $state<Tool>('arrow');
  let color = $state<ShapeColor>('playhead');
  let width = $state<2 | 4 | 6>(4);
  let text = $state('Press here');
  let showFor = $state(String((initial?.show_ms ?? 3000) / 1000));
  let selected = $state<number | null>(null);
  let draft = $state<Shape | null>(null);
  let saving = $state(false);
  let svg: SVGSVGElement | null = $state(null);
  let moveFrom: { x: number; y: number; orig: number[] } | null = null;

  function commit(next: Shape[]) {
    past = [...past, $state.snapshot(shapes) as Shape[]];
    future = [];
    shapes = next;
  }
  function undo() {
    const p = past.at(-1);
    if (!p) return;
    future = [$state.snapshot(shapes) as Shape[], ...future];
    past = past.slice(0, -1);
    shapes = p;
    selected = null;
  }
  function redo() {
    const f = future[0];
    if (!f) return;
    past = [...past, $state.snapshot(shapes) as Shape[]];
    future = future.slice(1);
    shapes = f;
  }
  function pt(e: PointerEvent): { x: number; y: number } {
    const r = svg!.getBoundingClientRect();
    const c = (v: number, max: number) => Math.max(0, Math.min(max, Math.round(v)));
    return { x: c(((e.clientX - r.left) / r.width) * 1000, 1000), y: c(((e.clientY - r.top) / r.height) * 562, 562) };
  }
  function hit(e: PointerEvent): number | null {
    const g = (e.target as Element).closest('[data-shape]');
    return g ? Number(g.getAttribute('data-shape')) : null;
  }
  function down(e: PointerEvent) {
    if (!svg) return;
    svg.setPointerCapture(e.pointerId);
    const p = pt(e);
    if (tool === 'select') {
      selected = hit(e);
      if (selected != null) moveFrom = { ...p, orig: [...(shapes[selected]?.points ?? [])] };
    } else if (tool === 'erase') {
      const h = hit(e);
      if (h != null) commit(shapes.filter((_, i) => i !== h));
    } else if (tool === 'text') {
      if (text.trim()) commit([...shapes, { type: 'text', color, width, points: [p.x, p.y], text: text.trim() }]);
    } else {
      draft = { type: tool, color, width, points: tool === 'pen' ? [p.x, p.y] : [p.x, p.y, p.x, p.y] };
    }
  }
  function move(e: PointerEvent) {
    const p = pt(e);
    if (draft) {
      draft = draft.type === 'pen' ? { ...draft, points: draft.points.length < 2000 ? [...draft.points, p.x, p.y] : draft.points } : { ...draft, points: [draft.points[0] ?? 0, draft.points[1] ?? 0, p.x, p.y] };
    } else if (moveFrom && selected != null && e.buttons) {
      const dx = p.x - moveFrom.x;
      const dy = p.y - moveFrom.y;
      const s = shapes[selected];
      if (s) s.points = moveFrom.orig.map((v, i) => Math.max(0, Math.min(i % 2 ? 562 : 1000, v + (i % 2 ? dy : dx))));
    }
  }
  function up() {
    if (draft) {
      const d = draft;
      draft = null;
      const [a = 0, b = 0, c = 0, dd = 0] = d.points;
      if (d.type === 'pen' ? d.points.length >= 4 : Math.hypot(c - a, dd - b) > 4) commit([...shapes, d]);
    } else if (moveFrom && selected != null) {
      const s = shapes[selected];
      if (s && s.points.some((v, i) => v !== moveFrom?.orig[i])) {
        past = [...past, $state.snapshot(shapes).map((x, i) => (i === selected ? { ...x, points: moveFrom!.orig } : x)) as Shape[]];
        future = [];
      }
    }
    moveFrom = null;
  }
  function nudge(dx: number, dy: number) {
    if (selected == null) return;
    const s = shapes[selected];
    if (!s) return;
    commit(shapes.map((x, i) => (i === selected ? { ...x, points: x.points.map((v, k) => Math.max(0, Math.min(k % 2 ? 562 : 1000, v + (k % 2 ? dy : dx)))) } : x)));
  }
  function remove(i: number) {
    commit(shapes.filter((_, k) => k !== i));
    selected = null;
  }
  function onkey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName)) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      if (e.shiftKey) redo();
      else undo();
    } else if (e.key.startsWith('Arrow') && selected != null) {
      const n = e.shiftKey ? 10 : 1;
      nudge(e.key === 'ArrowLeft' ? -n : e.key === 'ArrowRight' ? n : 0, e.key === 'ArrowUp' ? -n : e.key === 'ArrowDown' ? n : 0);
    } else if ((e.key === 'Delete' || e.key === 'Backspace') && selected != null) remove(selected);
    else if (e.key === 'Escape' && selected != null) {
      selected = null;
      e.stopPropagation();
    } else if (!e.ctrlKey && !e.metaKey && !e.altKey) {
      const tt = TOOLS.find((x) => x.key.toLowerCase() === e.key.toLowerCase());
      if (!tt) return;
      tool = tt.v;
    } else return;
    e.preventDefault();
  }
  const showMs = $derived(Math.round(Number(showFor) * 1000));
  const showErr = $derived(Number.isFinite(showMs) && showMs >= 500 && showMs <= 60000 ? null : 'Between 0.5 and 60 s.');
  async function save() {
    if (showErr) return;
    saving = true;
    try {
      await onsave(shapes.length ? { at_ms: transport.time, show_ms: showMs, shapes: $state.snapshot(shapes) as Shape[] } : null);
    } finally {
      saving = false;
    }
  }
  const shapeName = (s: Shape) => (s.type === 'text' ? `Text "${s.text ?? ''}"` : s.type === 'pen' ? 'Freehand' : s.type[0]!.toUpperCase() + s.type.slice(1));
</script>

<Modal open title="Telestrate: {item.title}" {onclose} width={1120}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="flex gap-3" onkeydown={onkey}>
    <div role="radiogroup" aria-label="Tool" class="flex flex-col gap-1">
      {#each TOOLS as t (t.v)}
        <button type="button" role="radio" aria-checked={tool === t.v} title="{t.label} ({t.key})" aria-label={t.label} class="u-btn h-10 w-10 text-xs {tool === t.v ? 'u-btn-primary' : 'u-btn-secondary'}" onclick={() => (tool = t.v)}>{t.key}</button>
      {/each}
    </div>
    <div class="flex min-w-0 flex-1 flex-col gap-2">
      <div class="flex flex-wrap items-center gap-2">
        <Button size="sm" onclick={undo} disabled={!past.length}>Undo</Button>
        <Button size="sm" onclick={redo} disabled={!future.length}>Redo</Button>
        <Button size="sm" onclick={() => shapes.length && commit([])}>Clear all</Button>
        <span class="num text-xs text-ink-2">Frame {tc(transport.time)}</span>
        <button type="button" class="u-btn u-btn-ghost h-7 px-2 text-xs" onclick={() => transport.step(-5)}>-0.2 s</button>
        <button type="button" class="u-btn u-btn-ghost h-7 px-2 text-xs" onclick={() => transport.step(5)}>+0.2 s</button>
        <div class="flex-1"></div>
        <div role="radiogroup" aria-label="Colour" class="flex gap-1">
          {#each COLORS as c (c.v)}
            <button type="button" role="radio" aria-checked={color === c.v} aria-label={c.label} class="h-6 w-6 rounded-full border border-line-strong {color === c.v ? 'ring-2 ring-accent ring-offset-1' : ''}" style="background: {c.css}" onclick={() => (color = c.v)}></button>
          {/each}
        </div>
        <div role="radiogroup" aria-label="Width" class="u-seg">
          {#each [2, 4, 6] as const as w (w)}
            <button type="button" role="radio" aria-checked={width === w} onclick={() => (width = w)}>{w}px</button>
          {/each}
        </div>
      </div>
      <Player {transport} matchId={item.match_id} kind={item.match_kind} durationMs={null} controls={false} compact>
        {#snippet overlay()}
          <svg
            bind:this={svg}
            viewBox="0 0 1000 562"
            preserveAspectRatio="none"
            class="absolute inset-0 h-full w-full {tool === 'select' ? 'cursor-default' : 'cursor-crosshair'}"
            role="img"
            aria-label="Telestration over frame at {tc(transport.time)}, {shapes.length} shapes"
            onpointerdown={down}
            onpointermove={move}
            onpointerup={up}
          >
            <TeleShapes shapes={draft ? [...shapes, draft] : shapes} {selected} />
          </svg>
        {/snippet}
      </Player>
      {#if !shapes.length}<p class="w-fit rounded-full bg-surface-2 px-3 py-1 text-xs text-ink-2">Pick a tool and draw on the frame.</p>{/if}
    </div>
    <div class="flex w-48 flex-none flex-col gap-2">
      <Input label="Text for the Text tool" bind:value={text} />
      <Input label="Show for (s)" numeric bind:value={showFor} error={showErr} />
      <h3 class="u-section-h">Shapes ({shapes.length})</h3>
      <ul class="flex max-h-64 flex-col gap-0.5 overflow-auto">
        {#each shapes as s, i (i)}
          <li class="flex items-center gap-1">
            <button type="button" class="flex-1 truncate rounded-sm px-2 py-1 text-left {selected === i ? 'bg-accent-soft text-accent-ink' : 'hover:bg-surface-2'}" aria-pressed={selected === i} onclick={() => (selected = selected === i ? null : i)}>{shapeName(s)}</button>
            <button type="button" class="u-btn u-btn-ghost h-6 w-6" aria-label="Delete {shapeName(s)}" onclick={() => remove(i)}>x</button>
          </li>
        {/each}
      </ul>
    </div>
  </div>
  {#snippet footer()}
    <Button onclick={onclose}>Cancel</Button>
    <Button variant="primary" loading={saving} disabled={Boolean(showErr)} onclick={save}>Save</Button>
  {/snippet}
</Modal>
