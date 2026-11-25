<script lang="ts" module>
  export interface Lane {
    button_id: number;
    name: string;
    color_token: string;
    kind: 'instance' | 'toggle';
  }
</script>

<script lang="ts">
  // Multi-lane coding timeline. Bars are positioned from the server's instances; an edge drag is an
  // optimistic PREVIEW only: ontrim (debounced 150 ms) PATCHes and the returned instance replaces it.
  import type { Instance } from '../api/types';
  import type { Transport } from '../transport.svelte';
  import { cvar } from '../codes';
  import { tc, mmss, secs, FRAME_MS } from '../time';
  import Kbd from '../components/Kbd.svelte';
  import SkeletonRows from '../components/SkeletonRows.svelte';
  import ErrorState from '../components/ErrorState.svelte';

  let {
    instances,
    lanes,
    transport,
    duration,
    status = 'ready',
    hotkeys = [],
    selectedId = $bindable(null),
    highlightId = null,
    ontrim,
    ondelete,
    onmanual,
    onescape,
    onretry,
    announce,
  }: {
    instances: Instance[];
    lanes: Lane[];
    transport: Transport;
    duration: number;
    status?: 'loading' | 'error' | 'ready';
    hotkeys?: string[];
    selectedId?: number | null;
    highlightId?: number | null;
    ontrim: (id: number, start: number, end: number) => Promise<unknown>;
    ondelete: (id: number) => void;
    onmanual?: (buttonId: number, start: number, end: number) => void;
    onescape?: () => void;
    onretry?: () => void;
    announce: (msg: string) => void;
  } = $props();

  const t = $derived(transport);
  let scroller: HTMLDivElement | null = $state(null);
  let viewW = $state(1000);
  let scrollX = $state(0);
  let pps = $state(2); // pixels per second
  let showEmpty = $state(true);
  let range = $state<{ a: number; b: number } | null>(null);
  let preview = $state<Record<number, { s: number; e: number }>>({});
  let dragging = $state<{ id: number; edge: 's' | 'e'; orig: { s: number; e: number }; sent: boolean } | null>(null);
  let focusId = $state<number | null>(null);
  const timers = new Map<number, ReturnType<typeof setTimeout>>();
  const seqs = new Map<number, number>();

  const trackW = $derived(Math.max(viewW, (duration / 1000) * pps));
  const fitPps = $derived(duration > 0 ? viewW / (duration / 1000) : 1);
  const maxPps = $derived(Math.max(viewW, fitPps * 2));
  const x = (ms: number) => (ms / 1000) * pps;
  const msAt = (px: number) => Math.max(0, Math.min(duration, Math.round((px / pps) * 1000)));

  const byLane = $derived.by(() => {
    const m = new Map<number, Instance[]>();
    for (const i of instances) {
      const a = m.get(i.button_id);
      if (a) a.push(i);
      else m.set(i.button_id, [i]);
    }
    return m;
  });
  const shown = $derived(lanes.filter((l) => showEmpty || (byLane.get(l.button_id)?.length ?? 0) > 0));

  function span(i: Instance): { s: number; e: number } {
    const p = preview[i.id];
    if (p) return p;
    return { s: i.start_ms, e: i.end_ms ?? Math.max(i.start_ms + FRAME_MS, t.time) };
  }
  /** Display layout only: overlapping bars in a lane go to a second sub-row. */
  function rows(list: Instance[]): Map<number, number> {
    const out = new Map<number, number>();
    let end0 = -1;
    for (const i of list) {
      const sp = span(i);
      if (sp.s >= end0) {
        out.set(i.id, 0);
        end0 = sp.e;
      } else out.set(i.id, 1);
    }
    return out;
  }

  // Ruler ticks for the visible range only.
  const ticks = $derived.by(() => {
    const steps = [1, 5, 10, 30, 60, 300, 600];
    const step = (steps.find((s) => s * pps >= 70) ?? 600) * 1000;
    const from = Math.floor(msAt(scrollX) / step) * step;
    const to = msAt(scrollX + viewW);
    const out: number[] = [];
    for (let m = from; m <= to + step; m += step) out.push(m);
    return out;
  });

  // Default zoom ~10 minutes in view; Follow keeps the playhead at 40% while playing.
  let zoomInit = false;
  $effect(() => {
    if (!zoomInit && duration > 0 && viewW > 0) {
      zoomInit = true;
      pps = Math.max(fitPps, viewW / 600);
    }
  });
  $effect(() => {
    const px = x(t.time);
    if (!scroller || !t.follow || !t.playing || dragging) return;
    const target = px - viewW * 0.4;
    if (Math.abs(scroller.scrollLeft - target) > 2) scroller.scrollLeft = target;
  });

  function setZoom(next: number, anchorPx = viewW * 0.4) {
    if (!scroller) return;
    const ms = msAt(scroller.scrollLeft + anchorPx);
    pps = Math.max(fitPps, Math.min(maxPps, next));
    queueMicrotask(() => {
      if (scroller) scroller.scrollLeft = x(ms) - anchorPx;
    });
  }
  function fit() {
    setZoom(fitPps, 0);
    if (scroller) scroller.scrollLeft = 0;
  }
  function onwheel(e: WheelEvent) {
    if (!(e.ctrlKey || e.metaKey) || !scroller) return;
    e.preventDefault();
    const r = scroller.getBoundingClientRect();
    setZoom(pps * (e.deltaY < 0 ? 1.2 : 1 / 1.2), e.clientX - r.left - laneHeadW());
  }
  function laneHeadW(): number {
    return scroller?.querySelector<HTMLElement>('[role="rowheader"]')?.offsetWidth ?? 144;
  }
  function trackX(e: PointerEvent | MouseEvent): number {
    const el = scroller?.querySelector<HTMLElement>('[data-track-origin]');
    if (!el) return 0;
    return e.clientX - el.getBoundingClientRect().left;
  }

  // ---- trim (preview + debounced PATCH; server reply is authoritative)
  function schedule(id: number, s: number, e: number) {
    clearTimeout(timers.get(id));
    timers.set(
      id,
      setTimeout(() => {
        timers.delete(id);
        const my = (seqs.get(id) ?? 0) + 1;
        seqs.set(id, my);
        if (dragging?.id === id) dragging.sent = true;
        ontrim(id, s, e)
          .catch(() => undefined)
          .finally(() => {
            if (seqs.get(id) === my && dragging?.id !== id && !timers.has(id)) {
              const { [id]: _drop, ...rest } = preview;
              preview = rest;
            }
          });
      }, 150),
    );
  }
  function startDrag(ev: PointerEvent, i: Instance, edge: 's' | 'e') {
    ev.stopPropagation();
    ev.preventDefault();
    (ev.currentTarget as HTMLElement).setPointerCapture(ev.pointerId);
    selectedId = i.id;
    const sp = span(i);
    dragging = { id: i.id, edge, orig: { ...sp }, sent: false };
    preview = { ...preview, [i.id]: { ...sp } };
  }
  function moveDrag(ev: PointerEvent) {
    const d = dragging;
    if (!d) return;
    const ms = msAt(trackX(ev));
    const cur = preview[d.id] ?? d.orig;
    const next = d.edge === 's' ? { s: Math.min(ms, cur.e - FRAME_MS), e: cur.e } : { s: cur.s, e: Math.max(ms, cur.s + FRAME_MS) };
    preview = { ...preview, [d.id]: next };
    schedule(d.id, next.s, next.e);
  }
  function endDrag() {
    const d = dragging;
    if (!d) return;
    dragging = null;
    const p = preview[d.id];
    if (!timers.has(d.id) && !d.sent) {
      const { [d.id]: _drop, ...rest } = preview;
      preview = rest;
    }
    if (p) announce(`${d.edge === 's' ? 'Start' : 'End'} moved to ${tc(d.edge === 's' ? p.s : p.e)}`);
  }
  function cancelDrag() {
    const d = dragging;
    if (!d) return;
    dragging = null;
    clearTimeout(timers.get(d.id));
    timers.delete(d.id);
    if (d.sent) {
      preview = { ...preview, [d.id]: d.orig };
      schedule(d.id, d.orig.s, d.orig.e);
    } else {
      const { [d.id]: _drop, ...rest } = preview;
      preview = rest;
    }
    announce('Trim cancelled');
  }
  function onWindowKey(e: KeyboardEvent) {
    if (dragging && e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      cancelDrag();
    }
  }

  // ---- ruler: click/drag to scrub, shift-drag for a range
  let rulerDrag: 'scrub' | 'range' | null = null;
  function rulerDown(e: PointerEvent) {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    const ms = msAt(trackX(e));
    if (e.shiftKey) {
      rulerDrag = 'range';
      range = { a: ms, b: ms };
    } else {
      rulerDrag = 'scrub';
      range = null;
      t.seek(ms);
    }
  }
  function rulerMove(e: PointerEvent) {
    if (!rulerDrag) return;
    const ms = msAt(trackX(e));
    if (rulerDrag === 'scrub') t.seek(ms);
    else if (range) range = { a: range.a, b: ms };
  }
  const rangeN = $derived(range ? { s: Math.min(range.a, range.b), e: Math.max(range.a, range.b) } : null);
  function zoomToRange() {
    if (!rangeN || rangeN.e - rangeN.s < 1000) return;
    pps = Math.max(fitPps, Math.min(maxPps, viewW / ((rangeN.e - rangeN.s) / 1000)));
    const s = rangeN.s;
    queueMicrotask(() => scroller && (scroller.scrollLeft = x(s)));
    range = null;
  }
  const selected = $derived(instances.find((i) => i.id === selectedId) ?? null);

  // ---- keyboard model (roving focus on bars)
  const tabTarget = $derived(focusId ?? selectedId ?? shown.map((l) => byLane.get(l.button_id)?.[0]?.id).find((v) => v != null) ?? null);
  function focusBar(id: number) {
    focusId = id;
    selectedId = id;
    queueMicrotask(() => {
      const el = scroller?.querySelector<HTMLElement>(`[data-bar="${id}"]`);
      el?.focus();
      el?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    });
  }
  function play(i: Instance) {
    t.playRange(i.start_ms, i.end_ms ?? t.duration);
  }
  function barKey(e: KeyboardEvent, i: Instance, laneIdx: number) {
    const list = byLane.get(i.button_id) ?? [];
    const idx = list.findIndex((x) => x.id === i.id);
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      const dir = e.key === 'ArrowLeft' ? -1 : 1;
      if (e.shiftKey) {
        if (i.end_ms == null) return;
        const step = (e.ctrlKey || e.metaKey ? 1000 : FRAME_MS) * dir;
        const sp = span(i);
        const next = e.altKey ? { s: Math.max(0, Math.min(sp.e - FRAME_MS, sp.s + step)), e: sp.e } : { s: sp.s, e: Math.min(duration, Math.max(sp.s + FRAME_MS, sp.e + step)) };
        preview = { ...preview, [i.id]: next };
        schedule(i.id, next.s, next.e);
        announce(`${e.altKey ? 'Start' : 'End'} moved to ${tc(e.altKey ? next.s : next.e)}`);
      } else {
        const n = list[idx + dir];
        if (n) focusBar(n.id);
      }
    } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      const dir = e.key === 'ArrowUp' ? -1 : 1;
      for (let li = laneIdx + dir; li >= 0 && li < shown.length; li += dir) {
        const other = byLane.get(shown[li]!.button_id) ?? [];
        if (!other.length) continue;
        const best = other.reduce((a, b) => (Math.abs(b.start_ms - i.start_ms) < Math.abs(a.start_ms - i.start_ms) ? b : a));
        focusBar(best.id);
        break;
      }
    } else if (e.key === 'Enter') play(i);
    else if (e.key === 'Delete' || e.key === 'Backspace') {
      const n = list[idx + 1] ?? list[idx - 1];
      ondelete(i.id);
      if (n) focusBar(n.id);
      else focusId = null;
    } else if (e.key === 'Escape') onescape?.();
    else if (e.key === '+' || e.key === '=') setZoom(pps * 1.5);
    else if (e.key === '-') setZoom(pps / 1.5);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
  function barLabel(i: Instance): string {
    const sp = span(i);
    const labs = i.labels.map((l) => l.name).join(', ');
    return `${i.code_name}, ${mmss(sp.s)} to ${i.end_ms == null ? 'running' : mmss(sp.e)}${labs ? `, labels ${labs}` : ''}`;
  }
  const zoomLog = $derived(Math.log(pps / fitPps) / Math.log(Math.max(1.0001, maxPps / fitPps)));
</script>

<svelte:window onkeydowncapture={onWindowKey} />

<div class="flex h-full min-h-0 flex-col overflow-hidden rounded-md border border-line bg-surface">
  {#if status === 'loading'}
    <div class="p-3" aria-busy="true"><table class="w-full"><tbody><SkeletonRows rows={6} cols={4} /></tbody></table></div>
  {:else if status === 'error'}
    <div class="grid flex-1 place-items-center" data-state="error"><ErrorState message="Couldn't load the timeline." {onretry} /></div>
  {:else}
    <div
      bind:this={scroller}
      bind:clientWidth={null, (w) => (viewW = Math.max(200, (w ?? 1144) - 144))}
      class="relative min-h-0 flex-1 overflow-auto"
      onscroll={() => (scrollX = scroller?.scrollLeft ?? 0)}
      {onwheel}
    >
      <div class="relative" style="width: calc(var(--lane-head-w) + {trackW}px)">
        <!-- Ruler (pointer scrub; keyboard scrubbing is the Player slider) -->
        <div class="sticky top-0 z-20 flex h-6 border-b border-line bg-surface" aria-hidden="true">
          <div class="sticky left-0 z-10 flex w-(--lane-head-w) flex-none items-center border-r border-line bg-surface px-2 text-2xs text-ink-3">{shown.length} lanes</div>
          <div
            class="relative flex-1 cursor-pointer select-none"
            data-track-origin
            role="presentation"
            onpointerdown={rulerDown}
            onpointermove={rulerMove}
            onpointerup={() => (rulerDrag = null)}
          >
            {#each ticks as m (m)}
              <span class="num absolute top-0 h-full border-l border-ruler-tick pl-1 text-2xs text-ink-3" style="left: {x(m)}px">{mmss(m)}</span>
            {/each}
            {#if rangeN}<div class="absolute inset-y-0 bg-selection" style="left: {x(rangeN.s)}px; width: {x(rangeN.e - rangeN.s)}px"></div>{/if}
            <svg class="absolute -top-px" style="left: {x(t.time) - 5}px" width="10" height="8" viewBox="0 0 10 8"><path d="M0 0h10L5 8z" fill="var(--u-playhead)" /></svg>
          </div>
        </div>

        <div role="grid" aria-label="Coding timeline" aria-rowcount={shown.length} class="relative">
          {#each shown as lane, li (lane.button_id)}
            {@const list = byLane.get(lane.button_id) ?? []}
            {@const sub = rows(list)}
            {@const stacked = [...sub.values()].some((v) => v === 1)}
            <div role="row" aria-label="{lane.name} lane, {list.length} instances" class="flex h-(--lane-h) border-b border-line {li % 2 ? 'bg-lane-alt' : 'bg-lane'} {list.length ? '' : 'opacity-60'}">
              <div role="rowheader" class="sticky left-0 z-10 flex w-(--lane-head-w) flex-none items-center gap-2 border-r border-line bg-lane-head px-2">
                <i class="u-swatch h-code" style={cvar(lane.color_token)}></i>
                <span class="flex-1 truncate">{lane.name}</span>
                <span class="num text-xs text-ink-2">{list.length}</span>
              </div>
              <div class="relative flex-1">
                {#each list as i (i.id)}
                  {@const sp = span(i)}
                  {@const w = Math.max(3, x(sp.e - sp.s))}
                  {@const r = sub.get(i.id) ?? 0}
                  {@const sel = selectedId === i.id}
                  <div
                    role="gridcell"
                    tabindex={tabTarget === i.id ? 0 : -1}
                    aria-selected={sel}
                    aria-label={barLabel(i)}
                    data-bar={i.id}
                    class="h-code group absolute flex items-center overflow-hidden rounded-xs text-2xs outline-offset-1 {sel ? 'outline-2 outline-accent' : ''} {highlightId === i.id && !sel ? 'outline-2 outline-ink' : ''}"
                    style="{cvar(i.color_token)}; left: {x(sp.s)}px; width: {w}px; top: {stacked ? (r ? 16 : 1) : 4}px; height: {stacked ? 15 : 24}px"
                    onclick={() => {
                      selectedId = i.id;
                      focusId = i.id;
                      t.seek(i.start_ms);
                    }}
                    ondblclick={() => play(i)}
                    onkeydown={(e) => barKey(e, i, li)}
                    onfocus={() => (focusId = i.id)}
                  >
                    {#if sel}<span class="pointer-events-none absolute inset-0 bg-selection"></span>{/if}
                    {#if i.kind === 'toggle'}<span class="ml-0.5 h-2.5 w-0.5 flex-none rounded-full bg-code-ink/60" aria-hidden="true"></span>{/if}
                    {#if w >= 56}<span class="pointer-events-none truncate px-1.5">{i.code_name}</span>{/if}
                    {#if i.end_ms != null}
                      <span
                        class="absolute inset-y-0 left-0 w-1.5 cursor-col-resize hover:border-l-2 hover:border-ink pointer-coarse:w-2.5"
                        data-edge="start"
                        role="presentation"
                        onpointerdown={(e) => startDrag(e, i, 's')}
                        onpointermove={moveDrag}
                        onpointerup={endDrag}
                      ></span>
                      <span
                        class="absolute inset-y-0 right-0 w-1.5 cursor-col-resize hover:border-r-2 hover:border-ink pointer-coarse:w-2.5"
                        data-edge="end"
                        role="presentation"
                        onpointerdown={(e) => startDrag(e, i, 'e')}
                        onpointermove={moveDrag}
                        onpointerup={endDrag}
                      ></span>
                    {/if}
                  </div>
                {/each}
              </div>
            </div>
          {/each}
          <div class="pointer-events-none absolute inset-y-0 w-0.5 bg-playhead {t.follow ? '' : 'opacity-60'}" style="left: calc(var(--lane-head-w) + {x(t.time) - 1}px)" aria-hidden="true"></div>
        </div>

        {#if dragging && preview[dragging.id]}
          {@const p = preview[dragging.id]!}
          <div class="num pointer-events-none fixed bottom-4 left-1/2 z-40 -translate-x-1/2 rounded-sm border border-line bg-surface px-2 py-1 text-xs shadow-[var(--shadow-2)]" role="status">
            {tc(p.s)} - {tc(p.e)} ({secs(p.e - p.s)})
          </div>
        {/if}
      </div>
      {#if instances.length === 0}
        <div class="pointer-events-none sticky left-0 top-10 flex w-full flex-col items-center gap-2 py-6 text-ink-2">
          <p>No instances yet. Press a hotkey while the footage plays.</p>
          {#if hotkeys.length}<p class="flex gap-1.5">{#each hotkeys.slice(0, 3) as k (k)}<Kbd>{k}</Kbd>{/each}</p>{/if}
        </div>
      {/if}
    </div>
    <div class="flex h-8 flex-none items-center gap-3 border-t border-line px-2 text-xs text-ink-2">
      <label class="flex items-center gap-1.5"><input type="checkbox" bind:checked={showEmpty} /> Show empty lanes</label>
      {#if rangeN}
        <span class="num">{tc(rangeN.s)} - {tc(rangeN.e)}</span>
        <button type="button" class="u-btn u-btn-secondary h-6 px-2" onclick={zoomToRange}>Zoom to range</button>
        {#if selected && onmanual && selected.kind === 'instance'}
          <button type="button" class="u-btn u-btn-secondary h-6 px-2" onclick={() => { if (rangeN) onmanual(selected.button_id, rangeN.s, rangeN.e); range = null; }}>Add {selected.code_name} here</button>
        {/if}
        <button type="button" class="u-btn u-btn-ghost h-6 px-2" onclick={() => (range = null)}>Clear</button>
      {/if}
      <div class="flex-1"></div>
      <label class="flex items-center gap-1.5">Zoom
        <input
          type="range"
          min="0"
          max="1"
          step="0.01"
          value={zoomLog}
          aria-valuetext="{Math.round(viewW / pps)} seconds in view"
          oninput={(e) => setZoom(fitPps * Math.pow(maxPps / fitPps, Number((e.currentTarget as HTMLInputElement).value)))}
          class="w-32"
        />
      </label>
      <button type="button" class="u-btn u-btn-secondary h-6 px-2" onclick={fit}>Fit</button>
    </div>
  {/if}
</div>
