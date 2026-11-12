<script lang="ts">
  import { ws } from '../workspace.svelte';
  import { DAYS, DAYS_LONG, SLOT, type Day } from '../engine/types';
  import { dateLabel, fmt, uid } from '../engine/time';

  let W = $state(800);
  const H = 300;
  const M = { l: 60, r: 14, t: 18, b: 28 };
  const open = $derived(ws.doc.location.open);
  const close = $derived(ws.doc.location.close);
  const iw = $derived(Math.max(200, W - M.l - M.r));
  const ih = H - M.t - M.b;
  const fc = $derived(ws.forecast[ws.day]);
  const hist = $derived(ws.history.map((w) => w[ws.day]));
  const yMax = $derived(Math.ceil(Math.max(...fc.map((f) => f.hi), ...hist.flat()) / 10) * 10 + 5);
  const xs = (i: number) => M.l + ((i * SLOT + SLOT / 2) / (close - open)) * iw;
  const xm = (m: number) => M.l + ((m - open) / (close - open)) * iw;
  const ys = (v: number) => M.t + ih - (v / yMax) * ih;
  const path = (vals: number[]) => vals.map((v, i) => `${i ? 'L' : 'M'}${xs(i).toFixed(1)},${ys(v).toFixed(1)}`).join('');
  const band = $derived(
    fc.map((f, i) => `${i ? 'L' : 'M'}${xs(i).toFixed(1)},${ys(f.hi).toFixed(1)}`).join('') +
      fc.map((_, k) => { const i = fc.length - 1 - k; return `L${xs(i).toFixed(1)},${ys(fc[i].lo).toFixed(1)}`; }).join('') + 'Z'
  );
  const yTicks = $derived(Array.from({ length: 5 }, (_, i) => Math.round((yMax / 4) * i)));
  const xTicks = $derived(Array.from({ length: Math.floor((close - open) / 120) + 1 }, (_, i) => open + i * 120));

  let hover = $state<number | null>(null);
  function onMove(e: PointerEvent) {
    const r = (e.currentTarget as SVGElement).getBoundingClientRect();
    const px = e.clientX - r.left;
    const i = Math.floor(((px - M.l) / iw) * fc.length);
    hover = i >= 0 && i < fc.length ? i : null;
  }

  const maxNeed = $derived(Math.max(...ws.required.flat(2), 1));

  const dayTotals = $derived(ws.transactions);
  const peakDay = $derived(Math.max(...dayTotals));

  // event form
  let evLabel = $state('');
  let evDay = $state<number>(5);
  let evStart = $state(9 * 60);
  let evEnd = $state(12 * 60);
  let evLift = $state(25);
  let evTried = $state(false);
  const evErrors = $derived({
    label: evLabel.trim() ? '' : 'Give the event a name, e.g. "Street fair".',
    time: evEnd > evStart ? '' : 'End time must be after the start time.',
    lift: evLift >= -90 && evLift <= 300 ? '' : 'Use a lift between −90% and 300%.'
  });
  const times = $derived.by(() => {
    const out: number[] = [];
    for (let t = open; t <= close; t += SLOT) out.push(t);
    return out;
  });
  function addEvent(e: SubmitEvent) {
    e.preventDefault();
    evTried = true;
    if (evErrors.label || evErrors.time || evErrors.lift) return;
    ws.edit((d) => d.events.push({ id: uid(), label: evLabel.trim(), day: evDay as Day, start: evStart, end: evEnd, liftPct: evLift }));
    ws.say(`Added "${evLabel.trim()}". Staffing needs updated.`);
    evLabel = '';
    evTried = false;
  }
</script>

<div class="grid grid-cols-7 gap-1.5" role="tablist" aria-label="Forecast day">
  {#each DAYS as d, i (d)}
    <button role="tab" aria-selected={ws.day === i} class="rounded-xl border p-2.5 text-left transition-colors {ws.day === i ? 'border-accent bg-surface' : 'border-line bg-surface/60 hover:bg-surface'}" onclick={() => (ws.day = i as Day)}>
      <div class="flex items-baseline justify-between"><span class="font-display text-[15px] font-bold {ws.day === i ? 'text-accent' : ''}">{d}</span><span class="text-[11px] text-muted">{dateLabel(ws.doc.weekStart, i)}</span></div>
      <div class="mt-2 flex h-10 items-end"><div class="w-full rounded-t-[3px] {ws.day === i ? 'bg-accent' : 'bg-faint/50'}" style="height:{(dayTotals[i] / peakDay) * 40}px"></div></div>
      <div class="num mt-1 text-[11px] text-muted">{Math.round(dayTotals[i])} tx{ws.doc.adjust[i] ? ` · ${ws.doc.adjust[i] > 0 ? '+' : ''}${ws.doc.adjust[i]}%` : ''}</div>
    </button>
  {/each}
</div>

<div class="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_340px]">
  <section class="panel min-w-0 p-4" aria-label="Demand forecast chart">
    <div class="flex flex-wrap items-baseline gap-x-4 gap-y-1">
      <h2 class="text-[18px] font-bold">{DAYS_LONG[ws.day]} demand</h2>
      <p class="text-[12.5px] text-muted">Transactions per 30 minutes. Thin lines are the last 8 {DAYS_LONG[ws.day]}s; the band is the 80% range.</p>
    </div>
    <div class="mt-3" bind:clientWidth={W}>
      <svg width={W} height={H} role="img" aria-label="Forecast chart" onpointermove={onMove} onpointerleave={() => (hover = null)}>
        {#each yTicks as t (t)}
          <line x1={M.l} x2={M.l + iw} y1={ys(t)} y2={ys(t)} stroke="var(--line)" />
          <text x={M.l - 8} y={ys(t) + 4} text-anchor="end" font-size="11" fill="var(--faint)" class="num">{t}</text>
        {/each}
        {#each xTicks as t (t)}
          <text x={xm(t)} y={H - 8} text-anchor="middle" font-size="11" fill="var(--faint)" class="num">{fmt(t)}</text>
        {/each}
        {#each ws.doc.events.filter((e) => e.day === ws.day) as ev (ev.id)}
          <rect x={xm(ev.start)} y={M.t} width={xm(ev.end) - xm(ev.start)} height={ih} fill="var(--accent-soft)" />
          <text x={xm(ev.start) + 6} y={M.t + 14} font-size="11" font-weight="600" fill="var(--accent)">{ev.label} · +{ev.liftPct}%</text>
        {/each}
        {#each hist as h, w (w)}
          <path d={path(h)} fill="none" stroke="var(--muted)" stroke-width="1" opacity={0.42 - w * 0.04} />
        {/each}
        <path d={band} fill="var(--accent)" opacity=".13" />
        <path d={path(fc.map((f) => f.base))} fill="none" stroke="var(--accent)" stroke-width="1.2" stroke-dasharray="3 3" opacity=".6" />
        <path d={path(fc.map((f) => f.mean))} fill="none" stroke="var(--accent)" stroke-width="2.4" stroke-linejoin="round" />
        {#if hover !== null}
          <line x1={xs(hover)} x2={xs(hover)} y1={M.t} y2={M.t + ih} stroke="var(--ink)" stroke-dasharray="2 3" opacity=".5" />
          <circle cx={xs(hover)} cy={ys(fc[hover].mean)} r="4.5" fill="var(--accent)" stroke="var(--surface)" stroke-width="2" />
        {/if}
      </svg>
      <div class="mt-1 flex flex-col gap-1" aria-label="Staff needed by role">
        {#each ws.doc.roles as r, ri (r.id)}
          <div class="role-{r.color} flex items-center">
            <span class="shrink-0 truncate pr-2 text-right text-[10.5px] font-semibold text-muted" style="width:{M.l}px">{r.name.replace(/^Shift /, '').replace(/^./, (c) => c.toUpperCase())}</span>
            <div class="flex h-6 overflow-hidden rounded" style="width:{iw}px">
              {#each ws.required[ws.day][ri] as n, i (i)}
                <span class="num grid flex-1 place-items-center border-r border-surface text-[10px] font-semibold"
                  style="background: color-mix(in oklab, var(--role) {12 + (n / maxNeed) * 58}%, var(--surface)); color: {n / maxNeed > 0.6 ? 'var(--surface)' : 'var(--ink)'}"
                  title="{r.name}: {n} needed at {fmt(open + i * SLOT)}">{n}</span>
              {/each}
            </div>
          </div>
        {/each}
      </div>
    </div>
    <div class="mt-3 flex min-h-[44px] flex-wrap items-center gap-x-6 gap-y-1 rounded-lg bg-sunk px-3 py-2 text-[12.5px]">
      {#if hover !== null}
        {@const f = fc[hover]}
        <span class="num font-semibold">{fmt(open + hover * SLOT)}</span>
        <span>Forecast <span class="num font-semibold">{f.mean.toFixed(0)}</span> <span class="text-muted num">({f.lo.toFixed(0)}–{f.hi.toFixed(0)})</span></span>
        {#if f.eventLabel}<span class="text-accent">{f.eventLabel}</span>{/if}
        {#each ws.doc.roles as r, ri (r.id)}
          <span class="role-{r.color} inline-flex items-center gap-1.5"><span class="size-2 rounded-full bg-[var(--role)]"></span>{r.name}: <span class="num font-semibold">{ws.required[ws.day][ri][hover]}</span></span>
        {/each}
      {:else}
        <span class="text-muted">Hover the chart to see the forecast and staff needed for each half-hour. The dashed line is the forecast before events and adjustments.</span>
      {/if}
    </div>
  </section>

  <aside class="flex flex-col gap-4">
    <section class="panel p-4">
      <h3 class="text-[15px] font-bold">Adjust {DAYS_LONG[ws.day]}</h3>
      <p class="hint mb-3">Know something the history doesn't? Nudge the whole day.</p>
      <label class="field">
        <span class="label flex justify-between">Demand change <span class="num text-ink">{ws.doc.adjust[ws.day] > 0 ? '+' : ''}{ws.doc.adjust[ws.day]}%</span></span>
        <input id="adjust-day" type="range" min="-30" max="50" step="5" value={ws.doc.adjust[ws.day]} class="accent-[var(--accent)]"
          oninput={(e) => { const v = Number(e.currentTarget.value); ws.edit((d) => (d.adjust[ws.day] = v), `adjust-${ws.day}`); }} />
      </label>
    </section>

    <section class="panel p-4">
      <h3 class="text-[15px] font-bold">Events</h3>
      <p class="hint mb-3">Local events lift demand for a window of time.</p>
      {#if ws.doc.events.length}
        <ul class="mb-3 flex flex-col gap-1.5">
          {#each ws.doc.events as ev (ev.id)}
            <li class="flex items-center gap-2 rounded-lg bg-sunk px-3 py-2 text-[12.5px]">
              <span class="flex min-w-0 flex-1 flex-col"><span class="font-semibold">{ev.label}</span><span class="num text-[11.5px] text-muted">{DAYS[ev.day]} {fmt(ev.start)}–{fmt(ev.end)} · {ev.liftPct > 0 ? '+' : ''}{ev.liftPct}%</span></span>
              <button class="btn btn-ghost btn-sm" aria-label="Remove {ev.label}" onclick={() => ws.edit((d) => (d.events = d.events.filter((x) => x.id !== ev.id)))}>Remove</button>
            </li>
          {/each}
        </ul>
      {/if}
      <form class="grid grid-cols-2 gap-2.5" onsubmit={addEvent} novalidate>
        <label class="field col-span-2">
          <span class="label">Event name</span>
          <input id="ev-label" class="input" placeholder="Street fair" bind:value={evLabel} aria-invalid={evTried && !!evErrors.label} />
          {#if evTried && evErrors.label}<span class="err">{evErrors.label}</span>{/if}
        </label>
        <label class="field"><span class="label">Day</span>
          <select id="ev-day" class="input" bind:value={evDay}>{#each DAYS_LONG as d, i (d)}<option value={i}>{d}</option>{/each}</select>
        </label>
        <label class="field"><span class="label">Demand lift %</span>
          <input id="ev-lift" class="input num" type="number" bind:value={evLift} aria-invalid={evTried && !!evErrors.lift} />
        </label>
        <label class="field"><span class="label">From</span>
          <select id="ev-start" class="input num" bind:value={evStart}>{#each times as t (t)}<option value={t}>{fmt(t)}</option>{/each}</select>
        </label>
        <label class="field"><span class="label">Until</span>
          <select id="ev-end" class="input num" bind:value={evEnd} aria-invalid={evTried && !!evErrors.time}>{#each times as t (t)}<option value={t}>{fmt(t)}</option>{/each}</select>
        </label>
        {#if evTried && (evErrors.time || evErrors.lift)}<span class="err col-span-2">{evErrors.time || evErrors.lift}</span>{/if}
        <button class="btn btn-primary col-span-2 justify-center" type="submit">Add event</button>
      </form>
    </section>

    <section class="panel p-4">
      <h3 class="text-[15px] font-bold">Labor standards</h3>
      <p class="hint mb-3">How much one person handles, and the floor minimum while open.</p>
      <div class="flex flex-col gap-2">
        <div class="grid grid-cols-[1fr_88px_72px] gap-2 text-[11px] font-semibold text-muted">
          <span>Role</span><span>Tx per 30 min</span><span>Minimum</span>
        </div>
        {#each ws.doc.roles as r, ri (r.id)}
          <div class="role-{r.color} grid grid-cols-[1fr_88px_72px] items-center gap-2">
            <span class="inline-flex items-center gap-1.5 text-[13px] font-semibold"><span class="size-2 rounded-full bg-[var(--role)]"></span>{r.name}</span>
            <input id="std-{r.id}" class="input num" type="number" min="0" value={r.perSlot} aria-label="{r.name} transactions per person per 30 minutes"
              onchange={(e) => { const v = Math.max(0, Number(e.currentTarget.value) || 0); ws.edit((d) => (d.roles[ri].perSlot = v)); }} />
            <input id="min-{r.id}" class="input num" type="number" min="0" max="9" value={r.min} aria-label="{r.name} minimum on the floor"
              onchange={(e) => { const v = Math.min(9, Math.max(0, Math.round(Number(e.currentTarget.value) || 0))); ws.edit((d) => (d.roles[ri].min = v)); }} />
          </div>
        {/each}
        <p class="hint">Shift lead has no volume standard: one lead is on the floor whenever the store is open.</p>
      </div>
    </section>
  </aside>
</div>
