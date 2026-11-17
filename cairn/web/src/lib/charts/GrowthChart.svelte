<script lang="ts">
  import type { StudentDetail, TestRow } from '../api/types';
  import { fmtDate, fmtDateLong, ordinal, parseDate, SEASON_LABEL } from '../format';
  import { DAY, linear, niceTicks } from './scale';

  let { detail, probesNeeded }: { detail: StudentDetail; probesNeeded: number } = $props();

  let width = $state(720);
  const H = 320;
  const M = { top: 34, right: 112, bottom: 30, left: 44 };

  const points = $derived(detail.tests.filter((t) => t.counted).sort((a, b) => a.date.localeCompare(b.date)));
  const t = (d: string) => parseDate(d).getTime();
  const today = new Date().setHours(0, 0, 0, 0);

  const xDomain = $derived.by(() => {
    const ds: number[] = [];
    for (const w of detail.windows) ds.push(t(w.start_date), t(w.end_date));
    for (const p of points) ds.push(t(p.date));
    if (detail.goal) ds.push(t(detail.goal.baseline_date), t(detail.goal.end_date));
    if (detail.trend) ds.push(t(detail.trend.start_date), t(detail.trend.end_date));
    for (const iv of detail.interventions) ds.push(t(iv.start_date), ...(iv.end_date ? [t(iv.end_date)] : []));
    if (ds.length === 0) ds.push(today - 120 * DAY, today);
    const lo = Math.min(...ds);
    const hi = Math.max(...ds);
    return [lo - 7 * DAY, hi + 7 * DAY] as const;
  });
  const yDomain = $derived.by(() => {
    const vs: number[] = [];
    for (const p of points) vs.push(p.cs - p.cs_se, p.cs + p.cs_se);
    if (detail.goal) vs.push(detail.goal.baseline_cs, detail.goal.target_cs);
    if (detail.trend) vs.push(detail.trend.start_cs, detail.trend.end_cs);
    if (vs.length === 0) vs.push(450, 550);
    const lo = Math.floor((Math.min(...vs) - 50) / 50) * 50;
    const hi = Math.ceil((Math.max(...vs) + 50) / 50) * 50;
    return [lo, hi] as const;
  });
  const x = $derived(linear(xDomain[0], xDomain[1], M.left, width - M.right));
  const y = $derived(linear(yDomain[0], yDomain[1], H - M.bottom, M.top));
  const yTicks = $derived(niceTicks(yDomain[0], yDomain[1], yDomain[1] - yDomain[0] > 400 ? 100 : 50));
  const xTicks = $derived.by(() => {
    const out: { at: number; label: string }[] = [];
    const d = new Date(xDomain[0]);
    d.setDate(1);
    d.setMonth(d.getMonth() + 1);
    const months = (xDomain[1] - xDomain[0]) / (30 * DAY);
    const every = width < 520 || months > 10 ? 2 : 1;
    let i = 0;
    while (d.getTime() <= xDomain[1]) {
      if (i++ % every === 0) out.push({ at: d.getTime(), label: d.toLocaleString('en-US', { month: 'short' }) });
      d.setMonth(d.getMonth() + 1);
    }
    return out;
  });

  let focused = $state<number | null>(null);
  const fp = $derived(focused !== null ? (points[focused] ?? null) : null);
  function describe(p: TestRow): string {
    const kind = p.kind === 'screening' ? 'Screening' : 'Probe';
    return `${fmtDateLong(p.date)}, ${kind}, CS ${p.cs} ± ${p.cs_se}${p.percentile !== null ? `, ${ordinal(p.percentile)} percentile` : ''}`;
  }
  function onkeydown(e: KeyboardEvent) {
    if (points.length === 0) return;
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft' || e.key === 'Home' || e.key === 'End') {
      e.preventDefault();
      const last = points.length - 1;
      if (e.key === 'Home') focused = 0;
      else if (e.key === 'End') focused = last;
      else if (focused === null) focused = e.key === 'ArrowRight' ? 0 : last;
      else focused = Math.max(0, Math.min(last, focused + (e.key === 'ArrowRight' ? 1 : -1)));
    }
  }
  function onpointermove(e: PointerEvent) {
    if (points.length === 0) return;
    const rect = (e.currentTarget as SVGElement).getBoundingClientRect();
    const px = e.clientX - rect.left;
    let best = 0;
    let bd = Infinity;
    points.forEach((p, i) => {
      const d = Math.abs(x(t(p.date)) - px);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    focused = bd < 40 ? best : null;
  }

  const goal = $derived(detail.goal);
  const trend = $derived(detail.trend);
  let showTable = $state(false);
  const summary = $derived(
    points.length === 0
      ? 'Growth chart. No tests yet.'
      : `Growth chart. ${points.length} points from ${fmtDate(points[0]?.date)} to ${fmtDate(points[points.length - 1]?.date)}, latest CS ${points[points.length - 1]?.cs}.${goal ? ` Goal ${goal.target_cs} by ${fmtDate(goal.end_date)}.` : ''} Use left and right arrows to step through points.`,
  );
</script>

<div class="flex flex-col gap-3">
  <div class="relative w-full" bind:clientWidth={width}>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div tabindex="0" role="group" aria-label={summary} class="rounded-md" {onkeydown} onblur={() => (focused = null)}>
      <svg {width} height={H} viewBox="0 0 {width} {H}" aria-hidden="true" class="block overflow-visible" {onpointermove} onpointerleave={() => (focused = null)}>
        <!-- window bands -->
        {#each detail.windows as w (w.id)}
          {@const x0 = Math.max(M.left, x(t(w.start_date)))}
          {@const x1 = Math.min(width - M.right, x(t(w.end_date) + DAY))}
          {#if x1 > x0}
            <rect x={x0} y={M.top - 20} width={x1 - x0} height={H - M.bottom - M.top + 20} class="fill-chart-grid" fill-opacity="0.55" />
            <text x={(x0 + x1) / 2} y={M.top - 7} text-anchor="middle" class="fill-muted text-xs font-semibold">{SEASON_LABEL[w.season]}</text>
          {/if}
        {/each}
        <!-- intervention phases -->
        {#each detail.interventions as iv (iv.id)}
          {@const x0 = Math.max(M.left, x(t(iv.start_date)))}
          {@const x1 = iv.end_date ? Math.min(width - M.right, x(t(iv.end_date))) : width - M.right}
          {#if x1 > x0}
            <rect x={x0} y={M.top} width={x1 - x0} height={H - M.bottom - M.top} class="fill-chart-phase" />
            <line x1={x0} x2={x0} y1={M.top} y2={H - M.bottom} class="stroke-chart-probe" stroke-width="1" stroke-dasharray="2 3" />
            <text x={x0 + 6} y={M.top + 14} class="fill-chart-probe text-xs font-semibold">Intervention: {iv.name}</text>
          {/if}
        {/each}
        <!-- grid -->
        {#each yTicks as v (v)}
          <line x1={M.left} x2={width - M.right} y1={y(v)} y2={y(v)} class="stroke-chart-grid" stroke-width="1" />
          <text x={M.left - 8} y={y(v) + 4} text-anchor="end" class="fill-muted text-xs num">{v}</text>
        {/each}
        {#each xTicks as tk (tk.at)}
          <text x={x(tk.at)} y={H - M.bottom + 18} text-anchor="middle" class="fill-muted text-xs">{tk.label}</text>
        {/each}
        <line x1={M.left} x2={width - M.right} y1={H - M.bottom} y2={H - M.bottom} class="stroke-border-strong" stroke-width="1" />

        {#if points.length === 0}
          <line x1={M.left + 10} x2={width - M.right - 10} y1={y((yDomain[0] + yDomain[1]) / 2)} y2={y((yDomain[0] + yDomain[1]) / 2)} class="stroke-border-strong" stroke-width="2" stroke-dasharray="6 6" />
        {/if}

        <!-- aim line -->
        {#if goal}
          {@const ax0 = x(t(goal.baseline_date))}
          {@const ay0 = y(goal.baseline_cs)}
          {@const ax1 = x(t(goal.end_date))}
          {@const ay1 = y(goal.target_cs)}
          <line x1={ax0} y1={ay0} x2={ax1} y2={ay1} class="stroke-chart-aim" stroke-width="2" stroke-dasharray="7 5" />
          <circle cx={ax1} cy={ay1} r="3.5" class="fill-chart-aim" />
          <text x={ax1 + 8} y={ay1 + 4} class="fill-chart-aim text-xs font-bold">Goal {goal.target_cs} by {fmtDate(goal.end_date)}</text>
        {/if}
        <!-- trend line -->
        {#if trend}
          <line x1={x(t(trend.start_date))} y1={y(trend.start_cs)} x2={x(t(trend.end_date))} y2={y(trend.end_cs)} class="stroke-chart-trend" stroke-width="2" stroke-dasharray={trend.provisional ? '4 4' : undefined} />
          <text x={x(t(trend.end_date)) + 8} y={y(trend.end_cs) + 4} class="fill-chart-trend text-xs font-bold">Trend {trend.slope_per_week >= 0 ? '+' : '−'}{Math.abs(trend.slope_per_week).toFixed(1)}/wk</text>
        {/if}

        <!-- points -->
        {#each points as p, i (p.session_id)}
          {@const px = x(t(p.date))}
          {#if p.kind === 'screening'}
            <line x1={px} x2={px} y1={y(p.cs - p.cs_se)} y2={y(p.cs + p.cs_se)} class="stroke-chart-screen" stroke-width="1.5" opacity="0.6" />
            <line x1={px - 4} x2={px + 4} y1={y(p.cs - p.cs_se)} y2={y(p.cs - p.cs_se)} class="stroke-chart-screen" stroke-width="1.5" opacity="0.6" />
            <line x1={px - 4} x2={px + 4} y1={y(p.cs + p.cs_se)} y2={y(p.cs + p.cs_se)} class="stroke-chart-screen" stroke-width="1.5" opacity="0.6" />
            <circle cx={px} cy={y(p.cs)} r="5" class="fill-chart-screen stroke-surface" stroke-width="1.5" />
          {:else}
            <circle cx={px} cy={y(p.cs)} r="3.5" class="fill-surface stroke-chart-probe" stroke-width="2" />
          {/if}
          {#if focused === i}<circle cx={px} cy={y(p.cs)} r="9" fill="none" class="stroke-focus" stroke-width="2" />{/if}
        {/each}
      </svg>
    </div>
    {#if fp}
      {@const left = Math.min(width - 200, Math.max(0, x(t(fp.date)) - 90))}
      <div class="pointer-events-none absolute z-10 w-48 rounded-md border border-border bg-surface px-3 py-2 text-xs shadow-md" style="left: {left}px; top: {Math.max(0, y(fp.cs) - 86)}px">
        <div class="font-semibold">{fmtDateLong(fp.date)} · {fp.kind === 'screening' ? 'Screening' : 'Probe'}</div>
        <div class="num">CS {fp.cs} <span class="text-muted">± {fp.cs_se}</span></div>
        {#if fp.percentile !== null}<div class="text-muted">{ordinal(fp.percentile)} percentile</div>{/if}
      </div>
    {/if}
    <p class="sr-only" aria-live="polite">{fp ? describe(fp) : ''}</p>
  </div>

  <div class="flex flex-wrap items-center gap-x-5 gap-y-2 text-xs text-muted">
    <span class="inline-flex items-center gap-1.5"><svg width="12" height="12" aria-hidden="true"><circle cx="6" cy="6" r="5" class="fill-chart-screen" /></svg>Screening ± SE</span>
    <span class="inline-flex items-center gap-1.5"><svg width="12" height="12" aria-hidden="true"><circle cx="6" cy="6" r="3.5" class="fill-surface stroke-chart-probe" stroke-width="2" /></svg>Probe</span>
    <span class="inline-flex items-center gap-1.5"><svg width="22" height="6" aria-hidden="true"><line x1="0" x2="22" y1="3" y2="3" class="stroke-chart-aim" stroke-width="2" stroke-dasharray="5 3" /></svg>Aim line</span>
    <span class="inline-flex items-center gap-1.5"><svg width="22" height="6" aria-hidden="true"><line x1="0" x2="22" y1="3" y2="3" class="stroke-chart-trend" stroke-width="2" stroke-dasharray={!trend || trend.provisional ? '4 3' : undefined} /></svg>{!trend || trend.provisional ? `Trend (needs ${probesNeeded} probes)` : 'Trend'}</span>
    <span class="inline-flex items-center gap-1.5"><svg width="14" height="10" aria-hidden="true"><rect width="14" height="10" class="fill-chart-phase stroke-chart-probe" stroke-width="1" /></svg>Intervention</span>
    <button type="button" class="link ml-auto text-xs" aria-expanded={showTable} onclick={() => (showTable = !showTable)}>{showTable ? 'Hide table' : 'Show as table'}</button>
  </div>

  {#if showTable}
    <table class="w-full text-sm">
      <caption class="sr-only">Growth chart data</caption>
      <thead class="text-muted"><tr class="h-9 border-b border-border"><th scope="col" class="text-left font-semibold">Date</th><th scope="col" class="text-left font-semibold">Type</th><th scope="col" class="text-right font-semibold">CS</th><th scope="col" class="text-right font-semibold">SE</th><th scope="col" class="text-right font-semibold">Percentile</th></tr></thead>
      <tbody>
        {#each points as p (p.session_id)}
          <tr class="h-9 border-b border-border"><td>{fmtDateLong(p.date)}</td><td>{p.kind === 'screening' ? 'Screening' : 'Probe'}</td><td class="text-right num">{p.cs}</td><td class="text-right num">{p.cs_se}</td><td class="text-right num">{p.percentile ?? '–'}</td></tr>
        {:else}
          <tr><td colspan="5" class="py-3 text-muted">No tests yet.</td></tr>
        {/each}
      </tbody>
    </table>
  {/if}
</div>
