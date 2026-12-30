<script lang="ts">
  import type { Insights } from '../../lib/api/types';
  import { URGENCY } from '../../lib/labels';
  import { LOCALE, TIME_ZONE } from '../../lib/format';
  import { span } from '../../lib/stores/clock.svelte';
  import Button from '../../lib/components/Button.svelte';

  // Weekly median turnaround, standard vs expedited. Lines named at their ends (no legend),
  // recessive grid, crosshair tooltip, and a table view. Values come straight from the API.
  let { series }: { series: Insights['turnaround']['series'] } = $props();

  const W = 720;
  const H = 240;
  const M = { top: 16, right: 96, bottom: 28, left: 48 };
  const COLOR = { standard: 'var(--u-chart-1)', expedited: 'var(--u-chart-2)' } as const;
  const dayFmt = new Intl.DateTimeFormat(LOCALE, { month: 'short', day: 'numeric', timeZone: TIME_ZONE });

  const URG = ['standard', 'expedited'] as const;
  let asTable = $state(false);
  let hover = $state<number | null>(null);

  const weeks = $derived([...new Set(series.flatMap((s) => s.points.map((p) => p.week_start)))].sort());
  const maxH = $derived(Math.max(1, ...series.flatMap((s) => s.points.map((p) => p.median_minutes / 60))));
  const yMax = $derived.by(() => {
    const steps = [6, 12, 24, 48, 72, 96, 120, 168, 240, 336];
    return steps.find((s) => s >= maxH) ?? Math.ceil(maxH / 24) * 24;
  });
  const ticks = $derived([0, yMax / 2, yMax]);
  const x = (i: number) => M.left + (weeks.length <= 1 ? (W - M.left - M.right) / 2 : (i * (W - M.left - M.right)) / (weeks.length - 1));
  const y = (hours: number) => M.top + (1 - hours / yMax) * (H - M.top - M.bottom);

  const lines = $derived(
    series.map((s) => {
      const pts = s.points.map((p) => ({ i: weeks.indexOf(p.week_start), h: p.median_minutes / 60, p }));
      return { urgency: s.urgency, pts, d: pts.map((q, k) => `${k ? 'L' : 'M'}${x(q.i)},${y(q.h)}`).join(' ') };
    }),
  );
  // End labels, nudged apart when the last points are close.
  const labels = $derived.by(() => {
    const ls = lines
      .filter((l) => l.pts.length)
      .map((l) => {
        const last = l.pts[l.pts.length - 1]!;
        return { urgency: l.urgency, x: x(last.i) + 10, y: y(last.h) };
      })
      .sort((a, b) => a.y - b.y);
    for (let k = 1; k < ls.length; k++) {
      const prev = ls[k - 1]!;
      const cur = ls[k]!;
      if (cur.y - prev.y < 16) cur.y = prev.y + 16;
    }
    return ls;
  });

  const summary = $derived.by(() => {
    const parts = lines
      .filter((l) => l.pts.length)
      .map((l) => `${URGENCY[l.urgency].toLowerCase()} ${span(Math.round(l.pts[l.pts.length - 1]!.h * 60))} in the latest week`);
    return `Weekly median turnaround over ${weeks.length} weeks: ${parts.join(', ')}.`;
  });

  function onmove(e: PointerEvent) {
    const svg = e.currentTarget as SVGSVGElement;
    const r = svg.getBoundingClientRect();
    const px = ((e.clientX - r.left) / r.width) * W;
    let best = 0;
    for (let i = 1; i < weeks.length; i++) if (Math.abs(x(i) - px) < Math.abs(x(best) - px)) best = i;
    hover = weeks.length ? best : null;
  }

  function valueAt(u: 'standard' | 'expedited', week: string) {
    return series.find((s) => s.urgency === u)?.points.find((p) => p.week_start === week) ?? null;
  }
</script>

<div class="flex flex-col gap-2">
  <div class="flex items-center justify-between">
    <h2 class="text-base font-semibold">Median turnaround by week</h2>
    <Button size="sm" variant="ghost" aria-pressed={asTable} onclick={() => (asTable = !asTable)}>{asTable ? 'Show as chart' : 'Show as table'}</Button>
  </div>
  {#if weeks.length === 0}
    <p class="text-sm text-ink-2">No decided requests in this period.</p>
  {:else if asTable}
    <table class="u-table max-w-xl">
      <caption class="sr-only">Median turnaround by week</caption>
      <thead><tr><th scope="col">Week of</th><th scope="col" class="r">Standard</th><th scope="col" class="r">Expedited</th></tr></thead>
      <tbody>
        {#each weeks as w (w)}
          {@const st = valueAt('standard', w)}
          {@const ex = valueAt('expedited', w)}
          <tr>
            <td>{dayFmt.format(new Date(w))}</td>
            <td class="r num">{st ? `${span(st.median_minutes)} (${st.count})` : '–'}</td>
            <td class="r num">{ex ? `${span(ex.median_minutes)} (${ex.count})` : '–'}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="text-xs text-ink-2">Median per week; decided requests in parentheses.</p>
  {:else}
    <div class="relative max-w-[760px]">
      <svg
        viewBox="0 0 {W} {H}"
        class="block h-auto w-full touch-none"
        role="img"
        aria-label={summary}
        onpointermove={onmove}
        onpointerleave={() => (hover = null)}
      >
        {#each ticks as t (t)}
          <line x1={M.left} x2={W - M.right} y1={y(t)} y2={y(t)} stroke="var(--u-grid)" stroke-width="1" />
          <text x={M.left - 8} y={y(t)} dy="0.32em" text-anchor="end" class="fill-ink-2 text-[11px]">{t}h</text>
        {/each}
        {#each weeks as w, i (w)}
          {#if weeks.length <= 8 || i % Math.ceil(weeks.length / 6) === 0 || i === weeks.length - 1}
            <text x={x(i)} y={H - 8} text-anchor="middle" class="fill-ink-2 text-[11px]">{dayFmt.format(new Date(w))}</text>
          {/if}
        {/each}
        {#if hover != null}
          <line x1={x(hover)} x2={x(hover)} y1={M.top} y2={H - M.bottom} stroke="var(--u-line-strong)" stroke-width="1" />
        {/if}
        {#each lines as l (l.urgency)}
          <path d={l.d} fill="none" stroke={COLOR[l.urgency]} stroke-width="2" stroke-linejoin="round" stroke-linecap="round" />
          {#each l.pts as q (q.i)}
            <circle cx={x(q.i)} cy={y(q.h)} r={hover === q.i ? 5 : 4} fill={COLOR[l.urgency]} stroke="var(--u-surface)" stroke-width="2" />
          {/each}
        {/each}
        {#each labels as lb (lb.urgency)}
          <text x={lb.x} y={lb.y} dy="0.32em" class="fill-ink text-[12px] font-medium">{URGENCY[lb.urgency]}</text>
        {/each}
      </svg>
      {#if hover != null}
        {@const w = weeks[hover]!}
        <div
          class="pointer-events-none absolute top-2 rounded-md border border-line bg-surface px-3 py-2 text-xs shadow-[var(--shadow-2)]"
          style="left: {Math.min((x(hover) / W) * 100, 70)}%"
        >
          <p class="font-semibold">Week of {dayFmt.format(new Date(w))}</p>
          {#each URG as u (u)}
            {@const v = valueAt(u, w)}
            <p class="flex items-center gap-2">
              <span class="inline-block h-0.5 w-3" style="background: {COLOR[u]}"></span>{URGENCY[u]}:
              <span class="num">{v ? span(v.median_minutes) : '–'}</span>{#if v}<span class="text-ink-2">({v.count})</span>{/if}
            </p>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>
