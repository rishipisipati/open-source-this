<script lang="ts">
  import { onMount } from 'svelte';
  import { store, ApiError } from '../lib/store.svelte';
  import { ui, typing } from '../lib/ui.svelte';
  import {
    toDay,
    fromDay,
    shortDate,
    longDate,
    monthYear,
    weekdayLetter,
    dayOfMonth,
    isWeekend,
    money,
  } from '../lib/dates';
  import { CHANNELS, channelLabel, type Channel, type Reservation } from '../lib/types';
  import Icon from '../lib/Icon.svelte';
  import { removeWithUndo } from '../lib/actions';

  const SPANS = [14, 28, 42] as const;

  let span = $state<number>(typeof window !== 'undefined' && window.innerWidth < 640 ? 14 : 28);
  let viewStart = $state(store.today - 3);
  let gridW = $state(900);
  let gridH = $state(600);
  const ROW_H = $derived(
    Math.round(Math.min(104, Math.max(64, (gridH - 60) / Math.max(1, store.properties.length)))),
  );
  let labelW = $derived(gridW < 640 ? 112 : 232);
  let dayW = $derived(Math.max(30, (gridW - labelW) / span));
  let viewEnd = $derived(viewStart + span);
  let days = $derived(Array.from({ length: span }, (_, i) => viewStart + i));
  let query = $state('');
  let hidden = $state<Channel[]>([]);
  let searchEl: HTMLInputElement | undefined = $state();

  const q = $derived(query.trim().toLowerCase());
  const matches = (r: Reservation) =>
    !q || r.guest_name.toLowerCase().includes(q) || r.notes.toLowerCase().includes(q);

  // ----- KPIs -----
  const kpi = $derived.by(() => {
    const t = store.today;
    const horizon = t + 30;
    let booked = 0;
    let revenueNights = 0;
    let revenue = 0;
    let arrivals = 0;
    let departures = 0;
    for (const r of store.reservations) {
      const s = toDay(r.start_date);
      const e = toDay(r.end_date);
      if (r.channel !== 'block') {
        booked += Math.max(0, Math.min(e, horizon) - Math.max(s, t));
        if (s === t) arrivals++;
        if (e === t) departures++;
        const nights = e - s;
        const inWin = Math.max(0, Math.min(e, horizon) - Math.max(s, t));
        if (nights > 0 && inWin > 0) {
          revenue += (r.total * inWin) / nights;
          revenueNights += inWin;
        }
      }
    }
    const cap = 30 * Math.max(1, store.properties.length);
    let turnovers = 0;
    const starts = new Set(store.reservations.map((r) => `${r.property_id}|${r.start_date}`));
    for (const r of store.reservations) {
      const e = toDay(r.end_date);
      if (e >= t && e < t + 7 && starts.has(`${r.property_id}|${r.end_date}`)) turnovers++;
    }
    return {
      occupancy: Math.round((booked / cap) * 100),
      arrivals,
      departures,
      turnovers,
      revenue,
      adr: revenueNights ? revenue / revenueNights : 0,
    };
  });

  // ----- per-day occupancy heat -----
  const heat = $derived.by(() => {
    const counts = new Map<number, number>();
    for (const r of store.reservations) {
      if (r.channel === 'block') continue;
      const s = Math.max(toDay(r.start_date), viewStart);
      const e = Math.min(toDay(r.end_date), viewEnd);
      for (let d = s; d < e; d++) counts.set(d, (counts.get(d) ?? 0) + 1);
    }
    return counts;
  });

  // ----- drag state -----
  type Drag = {
    kind: 'move' | 'start' | 'end' | 'create';
    id?: string;
    row: number;
    x0: number;
    y0: number;
    day0: number;
    s: number;
    e: number;
    dd: number;
    dr: number;
    moved: boolean;
  };
  let drag = $state<Drag | null>(null);
  let gridEl: HTMLDivElement | undefined = $state();

  const preview = $derived.by(() => {
    if (!drag) return null;
    const rowCount = store.properties.length;
    let s = drag.s;
    let e = drag.e;
    let row = drag.row;
    if (drag.kind === 'move') {
      s += drag.dd;
      e += drag.dd;
      row = Math.min(rowCount - 1, Math.max(0, drag.row + drag.dr));
    } else if (drag.kind === 'start') {
      s = Math.min(drag.s + drag.dd, drag.e - 1);
    } else if (drag.kind === 'end') {
      e = Math.max(drag.e + drag.dd, drag.s + 1);
    } else {
      // Selected cells are nights: check-in = first cell, check-out = day after last cell.
      s = drag.day0 + Math.min(0, drag.dd);
      e = drag.day0 + Math.max(0, drag.dd) + 1;
    }
    const prop = store.properties[row];
    const conflict = prop && e > s ? store.conflictFor(prop.id, s, e, drag.id) : undefined;
    const moving = drag.id ? store.reservationById.get(drag.id) : undefined;
    const tooSmall = !!(prop && moving && moving.channel !== 'block' && moving.guests > prop.max_guests);
    const problem = conflict
      ? `Overlaps ${conflict.guest_name || 'a block'}`
      : tooSmall
        ? `${prop!.short} sleeps only ${prop!.max_guests}`
        : null;
    return { s, e, row, conflict, problem };
  });

  function dayFromX(clientX: number) {
    const rect = gridEl!.getBoundingClientRect();
    const x = clientX - rect.left - labelW + gridEl!.scrollLeft;
    return viewStart + Math.floor(x / dayW);
  }

  function startDrag(ev: PointerEvent, kind: Drag['kind'], row: number, r?: Reservation) {
    if (ev.button !== 0) return;
    ev.preventDefault();
    ev.stopPropagation();
    const day0 = dayFromX(ev.clientX);
    drag = {
      kind,
      id: r?.id,
      row,
      x0: ev.clientX,
      y0: ev.clientY,
      day0,
      s: r ? toDay(r.start_date) : day0,
      e: r ? toDay(r.end_date) : day0,
      dd: 0,
      dr: 0,
      moved: false,
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function onMove(ev: PointerEvent) {
    if (!drag) return;
    const dx = ev.clientX - drag.x0;
    const dy = ev.clientY - drag.y0;
    if (Math.abs(dx) > 3 || Math.abs(dy) > 3) drag.moved = true;
    if (drag.kind === 'create') {
      // Drag selects nights: the day under the pointer becomes check-out.
      drag.dd = dayFromX(ev.clientX) - drag.day0;
    } else {
      drag.dd = Math.round(dx / dayW);
      drag.dr = Math.round(dy / ROW_H);
    }
  }

  async function onUp() {
    window.removeEventListener('pointermove', onMove);
    const d = drag;
    const p = preview;
    drag = null;
    if (!d || !p) return;
    if (d.kind === 'create') {
      if (!d.moved) {
        ui.selected = null;
        return;
      }
      ui.openNew({
        property_id: store.properties[p.row].id,
        start_date: fromDay(p.s),
        end_date: fromDay(p.e),
      });
      return;
    }
    const r = d.id ? store.reservationById.get(d.id) : undefined;
    if (!r) return;
    if (!d.moved) {
      ui.selected = r.id;
      return;
    }
    const patch: Partial<Reservation> = {};
    if (p.s !== toDay(r.start_date)) patch.start_date = fromDay(p.s);
    if (p.e !== toDay(r.end_date)) patch.end_date = fromDay(p.e);
    const pid = store.properties[p.row].id;
    if (pid !== r.property_id) patch.property_id = pid;
    if (Object.keys(patch).length === 0) return;
    ui.selected = r.id;
    if (p.problem) {
      store.toast('error', `Can't move ${r.guest_name || 'block'} there: ${p.problem}`);
      return;
    }
    await save(r, patch);
  }

  async function save(r: Reservation, patch: Partial<Reservation>) {
    const label = r.guest_name || 'Owner block';
    try {
      const saved = await store.update(r.id, patch);
      if (!saved) return;
      const prop = store.propertyById.get(saved.property_id);
      store.toast(
        'ok',
        `${label} → ${prop?.short ?? ''} · ${shortDate(toDay(saved.start_date))} – ${shortDate(toDay(saved.end_date))}`,
      );
    } catch (e) {
      const msg = e instanceof ApiError ? e.body.error : 'Could not save';
      store.toast('error', `Didn't move ${label}: ${msg}`);
    }
  }

  // ----- geometry -----
  function geom(s: number, e: number) {
    const total = span * dayW;
    let left = (s - viewStart + 0.5) * dayW + 2;
    let right = (e - viewStart + 0.5) * dayW - 2;
    const clipL = left < 0;
    const clipR = right > total;
    left = Math.max(left, 0);
    right = Math.min(right, total);
    return { left, width: Math.max(0, right - left), clipL, clipR };
  }

  const rows = $derived(
    store.properties.map((p) => {
      const list = store.reservations.filter(
        (r) =>
          r.property_id === p.id &&
          toDay(r.end_date) >= viewStart &&
          toDay(r.start_date) <= viewEnd &&
          !hidden.includes(r.channel),
      );
      let nights = 0;
      for (const r of list) {
        if (r.channel === 'block') continue;
        nights += Math.max(
          0,
          Math.min(toDay(r.end_date), viewEnd) - Math.max(toDay(r.start_date), viewStart),
        );
      }
      const starts = new Set(
        store.reservations.filter((r) => r.property_id === p.id).map((r) => r.start_date),
      );
      const turnovers = list
        .filter((r) => starts.has(r.end_date))
        .map((r) => toDay(r.end_date))
        .filter((d) => d >= viewStart && d < viewEnd);
      return { p, list, occ: Math.round((nights / span) * 100), turnovers };
    }),
  );

  const unreadBy = $derived(new Map(store.threads.map((t) => [t.reservation_id, t.unread])));

  // ----- hover card -----
  let hover = $state<{ r: Reservation; x: number; y: number } | null>(null);
  function showHover(ev: PointerEvent, r: Reservation) {
    if (drag) return;
    hover = { r, x: ev.clientX, y: ev.clientY };
  }

  // ----- keyboard -----
  function onKey(e: KeyboardEvent) {
    if (store.view !== 'calendar' || ui.drawer || ui.help || typing(e)) return;
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const sel = ui.selected ? store.reservationById.get(ui.selected) : undefined;
    const k = e.key;
    if (sel && (k === 'ArrowLeft' || k === 'ArrowRight')) {
      e.preventDefault();
      const d = k === 'ArrowLeft' ? -1 : 1;
      const s = toDay(sel.start_date);
      const en = toDay(sel.end_date);
      if (e.shiftKey) {
        if (en + d > s) save(sel, { end_date: fromDay(en + d) });
      } else save(sel, { start_date: fromDay(s + d), end_date: fromDay(en + d) });
      return;
    }
    if (sel && (k === 'ArrowUp' || k === 'ArrowDown')) {
      e.preventDefault();
      const i = store.properties.findIndex((p) => p.id === sel.property_id);
      const j = i + (k === 'ArrowUp' ? -1 : 1);
      if (j >= 0 && j < store.properties.length) save(sel, { property_id: store.properties[j].id });
      return;
    }
    if (k === 'ArrowLeft' || k === '[') {
      viewStart -= 7;
    } else if (k === 'ArrowRight' || k === ']') {
      viewStart += 7;
    } else if (k === 't') {
      viewStart = store.today - 3;
    } else if (k === 'n') {
      e.preventDefault();
      ui.openNew({ start_date: fromDay(store.today), end_date: fromDay(store.today + 2) });
    } else if (k === '/') {
      e.preventDefault();
      searchEl?.focus();
    } else if (k === '1' || k === '2' || k === '3') {
      span = SPANS[Number(k) - 1];
    } else if (k === 'Enter' && sel) {
      ui.openEdit(sel.id);
    } else if ((k === 'Delete' || k === 'Backspace') && sel) {
      e.preventDefault();
      removeWithUndo(sel);
    } else if (k === 'Escape') {
      ui.selected = null;
    } else if (k === 'm' && sel && sel.channel !== 'block') {
      store.openThread(sel.id);
    }
  }

  function toggleChannel(c: Channel) {
    hidden = hidden.includes(c) ? hidden.filter((x) => x !== c) : [...hidden, c];
  }

  onMount(() => {
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const chVar = (c: Channel) => `var(--color-ch-${c})`;
  const barStyle = (c: Channel, selected: boolean) =>
    selected
      ? `background:${chVar(c)};color:#fff;border-left:4px solid color-mix(in oklab, ${chVar(c)} 70%, #000)`
      : `background:color-mix(in oklab, ${chVar(c)} 15%, #fffdf8);color:color-mix(in oklab, ${chVar(c)} 55%, #1f1b16);border:1px solid color-mix(in oklab, ${chVar(c)} 28%, transparent);border-left:4px solid ${chVar(c)}`;
  const nightsOf = (r: Reservation) => toDay(r.end_date) - toDay(r.start_date);
</script>

<section class="flex h-full min-h-0 flex-col">
  <!-- Header -->
  <header class="flex flex-wrap items-end justify-between gap-4 px-5 pt-5 pb-4 md:px-8">
    <div>
      <p class="eyebrow">Multi-calendar</p>
      <h1 class="font-display text-[34px] leading-none font-[560] tracking-[-0.02em] text-ink">
        {monthYear(viewStart + Math.floor(span / 2))}
      </h1>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <div class="flex items-center rounded-lg border border-line-strong bg-panel p-0.5">
        <button class="rounded-md p-1.5 text-ink-2 hover:bg-sunk" aria-label="Previous week" onclick={() => (viewStart -= 7)}>
          <Icon name="left" />
        </button>
        <button class="rounded-md px-2.5 py-1 text-[13px] font-semibold hover:bg-sunk" onclick={() => (viewStart = store.today - 3)}>
          Today
        </button>
        <button class="rounded-md p-1.5 text-ink-2 hover:bg-sunk" aria-label="Next week" onclick={() => (viewStart += 7)}>
          <Icon name="right" />
        </button>
      </div>
      <div class="flex items-center rounded-lg border border-line-strong bg-panel p-0.5" role="group" aria-label="Zoom">
        {#each SPANS as s, i (s)}
          <button
            class="rounded-md px-2.5 py-1 text-[12.5px] font-medium transition {span === s ? 'bg-ink text-paper' : 'text-ink-2 hover:bg-sunk'}"
            onclick={() => (span = s)}
            title="Show {s / 7} weeks ({i + 1})">{s / 7}w</button
          >
        {/each}
      </div>
      <label class="relative">
        <span class="sr-only">Search guests</span>
        <Icon name="search" size={15} class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-muted" />
        <input
          bind:this={searchEl}
          bind:value={query}
          onkeydown={(e) => e.key === 'Escape' && ((query = ''), searchEl?.blur())}
          class="w-44 rounded-lg border border-line-strong bg-panel py-1.5 pr-8 pl-8 text-[13px] outline-none focus:border-ember focus:bg-white"
          placeholder="Find a guest…"
        />
        <span class="kbd absolute top-1/2 right-1.5 -translate-y-1/2">/</span>
      </label>
      <button class="btn-primary" onclick={() => ui.openNew({ start_date: fromDay(store.today), end_date: fromDay(store.today + 2) })}>
        <Icon name="plus" size={15} /> New stay <span class="ml-1 rounded bg-white/15 px-1 font-mono text-[10.5px]">N</span>
      </button>
    </div>
  </header>

  <!-- KPIs -->
  <div class="grid grid-cols-3 gap-px overflow-hidden border-y border-line bg-line lg:grid-cols-6">
    {#each [
      { label: 'Occupancy · next 30d', value: `${kpi.occupancy}%`, bar: kpi.occupancy },
      { label: 'Arriving today', value: kpi.arrivals },
      { label: 'Departing today', value: kpi.departures },
      { label: 'Same-day turnovers · 7d', value: kpi.turnovers, warn: kpi.turnovers > 4 },
      { label: 'Booked revenue · 30d', value: money(kpi.revenue) },
      { label: 'Avg nightly rate', value: money(kpi.adr) },
    ] as k, i (k.label)}
      <div class="bg-panel px-4 py-3 md:px-6 {i >= 3 ? 'hidden sm:block' : ''}">
        <div class="text-[11px] font-medium text-muted">{k.label}</div>
        <div class="mt-0.5 flex items-baseline gap-2 font-display text-[24px] leading-tight font-[520] tabular-nums">
          {k.value}
          {#if k.warn}<span class="rounded-full bg-glow/25 px-1.5 py-0.5 font-sans text-[10.5px] font-semibold text-ember">busy</span>{/if}
        </div>
        {#if k.bar !== undefined}
          <div class="mt-1.5 h-1 rounded-full bg-sunk"><div class="h-1 rounded-full bg-ember" style="width:{k.bar}%"></div></div>
        {/if}
      </div>
    {/each}
  </div>

  <!-- Legend -->
  <div class="hidden flex-wrap items-center gap-x-4 gap-y-2 px-5 py-3 text-[12px] sm:flex md:px-8">
    {#each CHANNELS as c (c.id)}
      <button
        class="flex items-center gap-1.5 rounded-full py-0.5 pr-2 pl-1 transition {hidden.includes(c.id) ? 'opacity-35' : 'hover:bg-sunk'}"
        onclick={() => toggleChannel(c.id)}
        aria-pressed={!hidden.includes(c.id)}
        title="Show/hide {c.label}"
      >
        <span class="h-2.5 w-2.5 rounded-[3px] {c.id === 'block' ? 'hatch border border-ch-block/60' : ''}" style={c.id === 'block' ? '' : `background:${chVar(c.id)}`}></span>
        <span class="font-medium text-ink-2">{c.label}</span>
      </button>
    {/each}
    <span class="flex items-center gap-1.5 text-muted"><span class="grid h-4 w-4 place-items-center rounded-full bg-glow text-ink"><Icon name="broom" size={10} /></span>same-day turnover</span>
    <span class="ml-auto hidden text-muted lg:inline">Drag across empty nights to book · drag a stay to move it · drag its edges to change dates</span>
  </div>

  <!-- Grid -->
  {#if store.loading}
    <div class="mx-5 flex-1 animate-pulse rounded-xl bg-sunk md:mx-8"></div>
  {:else if store.properties.length === 0}
    <div class="mx-8 grid flex-1 place-items-center rounded-xl border border-dashed border-line-strong text-muted">No listings yet.</div>
  {:else}
    <div
      bind:this={gridEl}
      bind:clientWidth={gridW}
      bind:clientHeight={gridH}
      class="scroll-thin relative mx-0 min-h-0 flex-1 overflow-auto border-t border-line bg-panel select-none md:mx-8 md:mb-6 md:rounded-xl md:border"
      role="grid"
      aria-label="Reservations calendar"
      tabindex="-1"
    >
      <div style="width:{labelW + span * dayW}px" class="relative">
        <!-- day header -->
        <div class="sticky top-0 z-20 flex border-b border-line bg-panel/95 backdrop-blur" style="height:58px">
          <div class="sticky left-0 z-10 flex items-end border-r border-line bg-panel px-4 pb-2" style="width:{labelW}px">
            <span class="eyebrow">{store.properties.length} listings</span>
          </div>
          {#each days as d (d)}
            {@const today = d === store.today}
            {@const occ = (heat.get(d) ?? 0) / store.properties.length}
            <div
              class="relative flex flex-col items-center justify-end border-r border-line/60 pb-1.5 {isWeekend(d) ? 'bg-sunk/50' : ''}"
              style="width:{dayW}px"
            >
              {#if dayOfMonth(d) === 1}
                <span class="text-[10px] font-bold tracking-wider text-ember uppercase">{shortDate(d).split(' ')[0]}</span>
              {:else}
                <span class="text-[10px] font-medium text-muted">{weekdayLetter(d)}</span>
              {/if}
              <span
                class="mt-0.5 grid h-6 w-6 place-items-center rounded-full font-mono text-[11.5px] {today ? 'bg-ink font-semibold text-glow' : 'text-ink-2'}"
                >{dayOfMonth(d)}</span
              >
              <span class="absolute right-1 bottom-0 left-1 h-[3px] rounded-t" style="background: color-mix(in oklab, var(--color-ember) {Math.round(occ * 100)}%, var(--color-sunk))" title="{Math.round(occ * 100)}% booked {longDate(d)}"></span>
            </div>
          {/each}
        </div>

        <!-- rows -->
        {#each rows as row, ri (row.p.id)}
          <div class="relative flex border-b border-line/80" style="height:{ROW_H}px">
            <div class="sticky left-0 z-10 flex items-center gap-3 border-r border-line bg-panel px-3 md:px-4" style="width:{labelW}px">
              <span class="h-8 w-1 shrink-0 rounded-full" style="background:{row.p.color}"></span>
              <div class="min-w-0 flex-1">
                <div class="truncate font-display text-[15px] leading-tight font-[560]">{row.p.name}</div>
                <div class="hidden truncate text-[11.5px] text-muted md:block">{row.p.city} · {money(row.p.nightly_rate)}/nt</div>
                <div class="mt-1 flex items-center gap-1.5">
                  <div class="h-1 flex-1 rounded-full bg-sunk"><div class="h-1 rounded-full" style="width:{row.occ}%;background:{row.p.color}"></div></div>
                  <span class="font-mono text-[10px] text-muted tabular-nums">{row.occ}%</span>
                </div>
              </div>
            </div>
            <!-- day cells (create surface) -->
            <div
              class="relative flex"
              role="presentation"
              onpointerdown={(e) => startDrag(e, 'create', ri)}
              ondblclick={(e) => {
                const d = dayFromX(e.clientX);
                ui.openNew({ property_id: row.p.id, start_date: fromDay(d), end_date: fromDay(d + 2) });
              }}
            >
              {#each days as d (d)}
                <div class="h-full border-r border-line/50 {isWeekend(d) ? 'bg-sunk/40' : ''} {d === store.today ? 'bg-glow/12' : ''} hover:bg-glow/10" style="width:{dayW}px"></div>
              {/each}

              {#each row.turnovers as t (t)}
                <div
                  class="pointer-events-none absolute bottom-1 z-[6] grid h-4 w-4 -translate-x-1/2 place-items-center rounded-full bg-glow text-ink shadow ring-2 ring-panel"
                  style="left:{(t - viewStart + 0.5) * dayW}px"
                  title="Same-day turnover {shortDate(t)}: out {row.p.checkout_time}, in {row.p.checkin_time}"
                >
                  <Icon name="broom" size={10} />
                </div>
              {/each}

              {#each row.list as r (r.id)}
                {@const g = geom(toDay(r.start_date), toDay(r.end_date))}
                {@const dragging = drag?.id === r.id && drag.moved}
                {@const sel = ui.selected === r.id}
                {@const dim = q && !matches(r)}
                {@const unread = unreadBy.get(r.id) ?? 0}
                {#if g.width > 0}
                  <div
                    class="group absolute top-1/2 -mt-[26px] z-[5] flex h-[46px] cursor-grab items-center overflow-hidden text-left transition-[opacity,box-shadow,transform] duration-150 active:cursor-grabbing
                      {g.clipL ? 'rounded-l-sm' : 'rounded-l-[10px]'} {g.clipR ? 'rounded-r-sm' : 'rounded-r-[10px]'}
                      {r.channel === 'block' ? 'hatch border border-dashed border-ch-block/70 bg-sunk text-ink-2' : 'shadow-[0_1px_2px_rgba(31,27,22,0.1)] hover:shadow-[0_4px_12px_-4px_rgba(31,27,22,0.3)]'}
                      {sel ? 'ring-2 ring-ink ring-offset-2 ring-offset-panel' : ''}
                      {dragging ? 'opacity-30' : ''} {dim ? 'opacity-20 saturate-0' : ''}"
                    style="left:{g.left}px;width:{g.width}px;{r.channel === 'block' ? '' : barStyle(r.channel, sel)}"
                    role="button"
                    tabindex="0"
                    aria-label="{r.guest_name || 'Owner block'}, {longDate(toDay(r.start_date))} to {longDate(toDay(r.end_date))}, {channelLabel(r.channel)}"
                    data-res={r.id}
                    onpointerdown={(e) => startDrag(e, 'move', ri, r)}
                    onpointerenter={(e) => showHover(e, r)}
                    onpointermove={(e) => hover && hover.r.id === r.id && (hover = { r, x: e.clientX, y: e.clientY })}
                    onpointerleave={() => (hover = null)}
                    ondblclick={() => ui.openEdit(r.id)}
                    onkeydown={(e) => e.key === 'Enter' && ui.openEdit(r.id)}
                    onfocus={() => (ui.selected = r.id)}
                  >
                    {#if !g.clipL}
                      <span
                        class="absolute inset-y-0 left-0 z-10 w-2 cursor-ew-resize opacity-0 group-hover:opacity-100"
                        role="presentation"
                        onpointerdown={(e) => startDrag(e, 'start', ri, r)}
                      ><span class="absolute top-1/2 left-0.5 h-5 w-1 -translate-y-1/2 rounded-full bg-current opacity-40"></span></span>
                    {/if}
                    <div class="min-w-0 flex-1 px-2.5 leading-tight">
                      <div class="flex items-center gap-1 truncate text-[12.5px] font-semibold">
                        {#if unread > 0}<span class="h-1.5 w-1.5 shrink-0 rounded-full bg-ember ring-2 ring-white"></span>{/if}
                        <span class="truncate">{r.guest_name || r.notes || 'Owner block'}</span>
                      </div>
                      {#if g.width > 70}
                        <div class="truncate text-[11px] opacity-80">
                          {nightsOf(r)} nt{#if r.channel !== 'block'} · {r.guests} <span class="sr-only">guests</span>{/if}
                          {#if g.width > 150 && r.channel !== 'block'} · {channelLabel(r.channel)}{/if}
                        </div>
                      {/if}
                    </div>
                    {#if !g.clipR}
                      <span
                        class="absolute inset-y-0 right-0 z-10 w-2 cursor-ew-resize opacity-0 group-hover:opacity-100"
                        role="presentation"
                        onpointerdown={(e) => startDrag(e, 'end', ri, r)}
                      ><span class="absolute top-1/2 right-0.5 h-5 w-1 -translate-y-1/2 rounded-full bg-current opacity-40"></span></span>
                    {/if}
                  </div>
                {/if}
              {/each}

              {#if preview && preview.row === ri && preview.e > preview.s && drag?.moved}
                {@const g = geom(preview.s, preview.e)}
                <div
                  class="pointer-events-none absolute top-1/2 -mt-[26px] z-[8] flex h-[46px] items-center justify-between rounded-[10px] border-2 border-dashed px-2.5 text-[11.5px] font-semibold
                    {preview.problem ? 'border-danger bg-danger/12 text-danger' : 'border-ink bg-glow/25 text-ink'}"
                  style="left:{g.left}px;width:{g.width}px"
                >
                  <span class="truncate">
                    {#if preview.problem}
                      {preview.problem}
                    {:else}
                      {shortDate(preview.s)} → {shortDate(preview.e)}
                    {/if}
                  </span>
                  <span class="font-mono">{preview.e - preview.s}nt</span>
                </div>
              {/if}
            </div>
          </div>
        {/each}

        <!-- today line -->
        {#if store.today >= viewStart && store.today < viewEnd}
          <div class="pointer-events-none absolute top-[58px] bottom-0 z-[7] w-px bg-ember/70" style="left:{labelW + (store.today - viewStart + 0.5) * dayW}px">
            <span class="absolute -top-1 -left-[3px] h-[7px] w-[7px] rounded-full bg-ember"></span>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</section>

{#if hover && !drag}
  {@const r = hover.r}
  {@const p = store.propertyById.get(r.property_id)}
  <div
    class="pointer-events-none fixed z-50 w-64 rounded-xl border border-line-strong bg-white/95 p-3 text-[12.5px] shadow-[0_12px_32px_-8px_rgba(31,27,22,0.35)] backdrop-blur"
    style="left:{Math.min(hover.x + 14, innerWidth - 270)}px;top:{Math.min(hover.y + 16, innerHeight - 170)}px"
  >
    <div class="flex items-center justify-between">
      <span class="font-display text-[15px] font-[600]">{r.guest_name || 'Owner block'}</span>
      <span class="rounded-full px-2 py-0.5 text-[10.5px] font-semibold text-white" style="background:{chVar(r.channel)}">{channelLabel(r.channel)}</span>
    </div>
    <div class="mt-1 text-muted">{p?.name}</div>
    <div class="mt-2 grid grid-cols-2 gap-y-1 text-ink-2">
      <span>Check-in</span><span class="text-right font-medium">{longDate(toDay(r.start_date))}</span>
      <span>Check-out</span><span class="text-right font-medium">{longDate(toDay(r.end_date))}</span>
      {#if r.channel !== 'block'}
        <span>Guests</span><span class="text-right font-medium">{r.guests}</span>
        <span>Total</span><span class="text-right font-medium">{money(r.total)}</span>
      {/if}
    </div>
    <div class="mt-2 border-t border-line pt-2 text-[11px] text-muted">
      <span class="kbd">Enter</span> edit · <span class="kbd">←</span><span class="kbd">→</span> move · <span class="kbd">M</span> message
    </div>
  </div>
{/if}
