<script lang="ts" module>
  import type { PlaceKind } from '../api/types';
  export interface StopInfo {
    name: string;
    kind: PlaceKind;
    duration_min: number | null;
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import type { Conflict, Evaluation, Layout, Severity } from '../api/types';
  import { clock, dayDate, addDays, dollars, km, mins, plural } from '../format';
  import { dayBg, dayBorderL, kindGlyph, kindText, sevBg, sevRank } from '../visual';
  import type { Pos } from './draft.svelte';

  // Day lanes of the DRAFT layout. Times, legs, spend and conflict markers are looked up in the last
  // evaluation response by place id; this component only arranges cards and reports moves.
  let {
    layout,
    evaluation,
    startDate,
    info,
    selectedDay = $bindable(0),
    selectedPlaceId = $bindable(null),
    dimmed = false,
    onmove,
    onremove,
    onfocusmap,
    onselectconflict,
    onalldays,
    announce,
  }: {
    layout: Layout;
    evaluation: Evaluation | null;
    startDate: string;
    info: (placeId: number) => StopInfo;
    selectedDay?: number;
    selectedPlaceId?: number | null;
    dimmed?: boolean;
    onmove: (from: Pos, to: Pos) => Pos | null;
    onremove: (p: Pos) => void;
    onfocusmap: (placeId: number) => void;
    onselectconflict?: (c: Conflict) => void;
    onalldays?: () => void;
    announce: (msg: string) => void;
  } = $props();

  let root: HTMLDivElement | null = $state(null);
  let folded = $state<Record<number, boolean>>({});
  let rovingId = $state<number | null>(null);

  const evalStop = (d: number, id: number) => evaluation?.days.find((x) => x.day_index === d)?.stops.find((s) => s.place.id === id);
  const evalDay = (d: number) => evaluation?.days.find((x) => x.day_index === d);
  function legBefore(d: number, i: number) {
    const day = evalDay(d);
    const stops = layout.days[d]?.stops ?? [];
    const prev = stops[i - 1]?.place_id;
    const cur = stops[i]?.place_id;
    return day?.legs.find((l) => l.from_place_id === prev && l.to_place_id === cur) ?? null;
  }
  function cardConflicts(d: number, id: number): Conflict[] {
    return (evaluation?.conflicts ?? []).filter((c) => c.place_id === id && (c.day_index == null || c.day_index === d));
  }
  function worst(cs: Conflict[]): Severity | null {
    return cs.reduce<Severity | null>((w, c) => (w == null || sevRank[c.severity] < sevRank[w] ? c.severity : w), null);
  }
  const markGlyph: Record<Severity, string> = { error: '!', warn: '▲', info: 'i' };
  const first = $derived(layout.days.flatMap((d) => d.stops)[0]?.place_id ?? null);
  const tabbable = $derived(rovingId != null && layout.days.some((d) => d.stops.some((s) => s.place_id === rovingId)) ? rovingId : (selectedPlaceId ?? first));

  function where(id: number): Pos | null {
    for (let d = 0; d < layout.days.length; d++) {
      const i = layout.days[d]!.stops.findIndex((s) => s.place_id === id);
      if (i >= 0) return { day: d, index: i };
    }
    return null;
  }
  async function focusCard(id: number) {
    rovingId = id;
    await tick();
    root?.querySelector<HTMLElement>(`[data-card="${id}"]`)?.focus();
  }
  function select(id: number) {
    selectedPlaceId = id;
    const p = where(id);
    if (p) selectedDay = p.day;
  }
  async function doMove(id: number, to: Pos) {
    const from = where(id);
    if (!from) return;
    const r = onmove(from, to);
    if (!r) return;
    selectedPlaceId = id;
    selectedDay = r.day;
    announce(`Moved to Day ${r.day + 1}, position ${r.index + 1} of ${layout.days[r.day]?.stops.length ?? 0}.`);
    await focusCard(id);
  }

  function onkey(e: KeyboardEvent, id: number) {
    const p = where(id);
    if (!p) return;
    const lane = layout.days[p.day]!.stops;
    const mod = e.altKey || e.shiftKey;
    const key = e.key;
    const handled = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    if (key === 'ArrowLeft' || key === 'ArrowRight') {
      handled();
      const dir = key === 'ArrowLeft' ? -1 : 1;
      if (mod) void doMove(id, { day: p.day, index: p.index + dir });
      else {
        const n = lane[p.index + dir];
        if (n) void focusCard(n.place_id);
      }
    } else if (key === 'ArrowUp' || key === 'ArrowDown') {
      handled();
      const d = p.day + (key === 'ArrowUp' ? -1 : 1);
      if (d < 0 || d >= layout.days.length) return;
      if (e.altKey) void doMove(id, { day: d, index: p.index });
      else {
        const other = layout.days[d]!.stops;
        const n = other[Math.min(p.index, other.length - 1)];
        if (n) void focusCard(n.place_id);
      }
    } else if (key === '[' || key === ']') {
      handled();
      const d = p.day + (key === '[' ? -1 : 1);
      if (d >= 0 && d < layout.days.length) void doMove(id, { day: d, index: layout.days[d]!.stops.length });
    } else if (key === 'Delete' || key === 'Backspace') {
      handled();
      const next = lane[p.index + 1] ?? lane[p.index - 1];
      onremove(p);
      if (next) void focusCard(next.place_id);
    } else if (key === 'Enter' || key === ' ') {
      handled();
      select(id);
      onfocusmap(id);
    } else if (key === 'Escape') {
      if (selectedPlaceId != null) {
        handled();
        selectedPlaceId = null;
      }
    }
  }

  // ------------------------------------------------------------------ pointer drag and drop
  type Drag = { id: number; from: Pos; sx: number; sy: number; x: number; y: number; active: boolean; pid: number };
  let drag = $state<Drag | null>(null);
  let drop = $state<Pos | null>(null);

  function onpointerdown(e: PointerEvent, id: number) {
    if (e.button !== 0 || (e.target as Element).closest('[data-marker]')) return;
    const from = where(id);
    if (!from) return;
    drag = { id, from, sx: e.clientX, sy: e.clientY, x: e.clientX, y: e.clientY, active: false, pid: e.pointerId };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function target(x: number, y: number, id: number): Pos | null {
    if (!root) return null;
    const lanes = Array.from(root.querySelectorAll<HTMLElement>('[data-lane]'));
    const lane = lanes.find((l) => {
      const r = l.getBoundingClientRect();
      return y >= r.top && y <= r.bottom;
    });
    if (!lane) return null;
    const day = Number(lane.dataset.lane);
    const cards = Array.from(lane.querySelectorAll<HTMLElement>('[data-card]')).filter((c) => Number(c.dataset.card) !== id);
    let index = cards.length;
    for (let i = 0; i < cards.length; i++) {
      const r = cards[i]!.getBoundingClientRect();
      if (x < r.left + r.width / 2) {
        index = i;
        break;
      }
    }
    return { day, index };
  }
  function onpointermove(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pid) return;
    drag.x = e.clientX;
    drag.y = e.clientY;
    if (!drag.active && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) >= 4) {
      drag.active = true;
      select(drag.id);
      const n = layout.days[drag.from.day]?.stops.length ?? 0;
      announce(`Picked up ${info(drag.id).name}. Day ${drag.from.day + 1}, position ${drag.from.index + 1} of ${n}.`);
    }
    if (drag.active) drop = target(e.clientX, e.clientY, drag.id);
  }
  function onpointerup(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pid) return;
    const d = drag;
    const to = drop;
    drag = null;
    drop = null;
    if (!d.active) {
      select(d.id);
      rovingId = d.id;
      return;
    }
    if (to) void doMove(d.id, to);
    else cancelDrag(d);
  }
  function cancelDrag(d: Drag) {
    announce(`Drop cancelled. Back in Day ${d.from.day + 1}, position ${d.from.index + 1}.`);
  }
  function onwindowkey(e: KeyboardEvent) {
    if (drag?.active && e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      const d = drag;
      drag = null;
      drop = null;
      cancelDrag(d);
    }
  }

  function laneHead(e: MouseEvent, d: number) {
    if (e.shiftKey) {
      onalldays?.();
      return;
    }
    if (selectedDay === d) folded = { ...folded, [d]: !folded[d] };
    selectedDay = d;
  }
</script>

<svelte:window onkeydowncapture={onwindowkey} />

<div
  bind:this={root}
  class="grid min-h-0 flex-1 auto-rows-[minmax(4.75rem,1fr)] overflow-y-auto transition-opacity {dimmed ? 'opacity-60' : ''}"
  role="group"
  aria-label="Day timeline"
>
  {#each layout.days as day, d (d)}
    {@const ev = evalDay(d)}
    <div
      class="grid grid-cols-[8.25rem_1fr] border-b border-line {d % 2 ? 'bg-lane-alt' : 'bg-lane'} {drag?.active && drop?.day === d ? 'bg-surface-3' : ''}"
      data-lane={d}
      role="region"
      aria-label="Day {d + 1}"
    >
      <button
        type="button"
        class="flex flex-col justify-center gap-0.5 border-r border-line bg-lane-head px-3 py-2 text-left {selectedDay === d ? 'shadow-[inset_3px_0_0_var(--u-accent)]' : ''}"
        aria-expanded={!folded[d]}
        aria-current={selectedDay === d ? 'true' : undefined}
        title="Select day; click again to fold. Shift+click shows all days."
        onclick={(e) => laneHead(e, d)}
      >
        <span class="flex items-center gap-2 font-semibold">
          <span class="grid h-5.5 w-5.5 place-items-center rounded-sm text-xs font-bold text-ink-inverse {dayBg(d)}">{d + 1}</span>
          {dayDate(ev?.date ?? addDays(startDate, d))}
        </span>
        <small class="num text-xs text-ink-2">{plural(day.stops.length, 'stop')} · {dollars(ev?.spend_cents ?? 0)}</small>
      </button>

      {#if folded[d]}
        <p class="flex items-center truncate px-3 text-ink-2">
          {day.stops.map((s) => info(s.place_id).name).join(' · ') || 'No stops'}
        </p>
      {:else}
        <ol class="flex min-w-0 items-center overflow-x-auto px-3 py-2" aria-label="Day {d + 1} stops">
          {#each day.stops as s, i (s.place_id)}
            {@const st = evalStop(d, s.place_id)}
            {@const inf = info(s.place_id)}
            {@const cs = cardConflicts(d, s.place_id)}
            {@const sev = worst(cs)}
            {@const leg = i > 0 ? legBefore(d, i) : null}
            {#if drag?.active && drop?.day === d && drop.index === i}
              <li class="ml-2 h-14 w-(--size-stop-card) flex-none rounded-md border-2 border-dashed border-drop bg-ghost" aria-hidden="true" data-drop></li>
            {/if}
            {#if i > 0}
              <li class="w-14 flex-none px-1 text-center text-2xs leading-3.5 text-ink-3" aria-label={leg ? `${leg.minutes} min, ${km(leg.distance_m)} by ${leg.mode}` : 'Travel time pending'}>
                <span class="mx-1 mb-1 block border-t-2 border-dotted border-line-strong" aria-hidden="true"></span>
                <span class="num block" aria-hidden="true">{leg ? `${leg.minutes} min` : '–'}</span>
                <span class="num block" aria-hidden="true">{leg ? km(leg.distance_m) : ''}</span>
              </li>
            {/if}
            <li class="relative flex-none">
              <div
                data-card={s.place_id}
                role="button"
                tabindex={tabbable === s.place_id ? 0 : -1}
                aria-pressed={selectedPlaceId === s.place_id}
                aria-describedby={cs.length ? `cm-${s.place_id}` : undefined}
                aria-keyshortcuts="Alt+ArrowLeft Alt+ArrowRight Alt+ArrowUp Alt+ArrowDown [ ] Delete"
                class="grid h-14 w-(--size-stop-card) touch-none select-none content-center rounded-md border border-l-4 px-2 py-1 shadow-[var(--shadow-1)] transition-[opacity,box-shadow] duration-120 ease-(--ease-out-quick)
                  {dayBorderL(d)}
                  {sev === 'error' ? 'border-danger bg-danger-soft' : sev === 'warn' ? 'border-warn bg-card' : 'border-line-strong bg-card'}
                  {selectedPlaceId === s.place_id ? 'outline-2 outline-offset-2 outline-accent' : ''}
                  {drag?.active && drag.id === s.place_id ? 'opacity-60 shadow-[var(--shadow-2)]' : ''}"
                onkeydown={(e) => onkey(e, s.place_id)}
                onfocus={() => (rovingId = s.place_id)}
                onpointerdown={(e) => onpointerdown(e, s.place_id)}
                {onpointermove}
                {onpointerup}
                onpointercancel={onpointerup}
              >
                <span class="flex justify-between text-xs text-ink-2">
                  <span class="num font-semibold text-ink">
                    {#if s.pinned_start_min != null}<span aria-hidden="true">⊙ </span><span class="sr-only">pinned </span>{/if}{st ? clock(st.arrive_min) : '--:--'}
                  </span>
                  <span class="num">{mins(st ? st.leave_min - st.start_min : inf.duration_min)}</span>
                </span>
                <span class="flex min-w-0 items-center gap-1 font-semibold">
                  <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" class="shrink-0 {kindText[inf.kind]}" aria-hidden="true"><path d={kindGlyph[inf.kind]} /></svg>
                  <span class="truncate">{inf.name}</span>
                </span>
                <span class="sr-only">, day {d + 1}, position {i + 1} of {day.stops.length}</span>
              </div>
              {#if sev && cs[0]}
                <button
                  type="button"
                  data-marker
                  tabindex="-1"
                  class="absolute -right-1.5 -top-2 grid h-4.5 w-4.5 place-items-center rounded-full text-2xs font-extrabold text-ink-inverse {sevBg[sev]}"
                  title={cs.map((c) => c.title).join('; ')}
                  aria-label="Show conflict: {cs[0].title}"
                  onclick={() => cs[0] && onselectconflict?.(cs[0])}>{markGlyph[sev]}</button
                >
                <span id="cm-{s.place_id}" class="sr-only">{cs.map((c) => `${c.title}. ${c.message}`).join(' ')}</span>
              {/if}
            </li>
          {/each}
          {#if drag?.active && drop?.day === d && drop.index >= day.stops.filter((s) => s.place_id !== drag?.id).length}
            <li class="ml-2 h-14 w-(--size-stop-card) flex-none rounded-md border-2 border-dashed border-drop bg-ghost" aria-hidden="true" data-drop></li>
          {/if}
          {#if day.stops.length === 0 && !drag?.active}
            <li class="text-ink-3">No stops on this day.</li>
          {/if}
        </ol>
      {/if}
    </div>
  {/each}
</div>

{#if drag?.active}
  <div
    class="pointer-events-none fixed z-50 grid h-14 w-(--size-stop-card) content-center rounded-md border border-l-4 border-line-strong bg-card px-2 font-semibold shadow-[var(--shadow-2)] {dayBorderL(drag.from.day)}"
    style="left: {drag.x - 40}px; top: {drag.y - 28}px"
    aria-hidden="true"
  >
    <span class="truncate">{info(drag.id).name}</span>
  </div>
{/if}
