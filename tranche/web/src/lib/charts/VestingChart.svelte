<script lang="ts">
  /** Step-area vesting chart (flows F8): cliff marker, today line, exercise dots, keyboard crosshair, data table. */
  import { fmtDate, fmtMonthYear, fmtShares } from '../format';
  import { niceTicks } from './series';

  interface Props {
    points: { date: string; vested: number }[];
    total: number;
    today: string;
    cliffDate?: string | null;
    exercises?: { date: string; quantity: number }[];
    label: string;
    height?: number;
    compact?: boolean;
  }
  let { points, total, today, cliffDate = null, exercises = [], label, height = 180, compact = false }: Props = $props();

  let width = $state(600);
  const m = $derived({ top: 14, right: 12, bottom: 22, left: compact ? 8 : 52 });
  const pw = $derived(Math.max(50, width - m.left - m.right));
  const ph = $derived(height - m.top - m.bottom);
  const t = (d: string) => Date.parse(d + 'T00:00:00Z');
  const t0 = $derived(points.length ? t((points[0] as { date: string }).date) : 0);
  const t1 = $derived(points.length ? t((points[points.length - 1] as { date: string }).date) : 1);
  const sx = (d: string) => m.left + ((t(d) - t0) / Math.max(1, t1 - t0)) * pw;
  const yTicks = $derived(niceTicks(Math.max(1, total), 4));
  const yMax = $derived(yTicks[yTicks.length - 1] ?? total);
  const sy = (v: number) => m.top + ph - (v / Math.max(1, yMax)) * ph;

  const area = $derived.by(() => {
    if (!points.length) return '';
    let d = `M ${sx((points[0] as { date: string }).date)} ${sy(0)}`;
    let prev = 0;
    for (const p of points) {
      const x = sx(p.date);
      d += ` L ${x} ${sy(prev)} L ${x} ${sy(p.vested)}`;
      prev = p.vested;
    }
    d += ` L ${sx((points[points.length - 1] as { date: string }).date)} ${sy(0)} Z`;
    return d;
  });
  const line = $derived(area.replace(/ Z$/, '').replace(/ L [\d.]+ [\d.]+$/, ''));

  function vestedAt(d: string): number {
    let v = 0;
    for (const p of points) if (p.date <= d) v = p.vested;
    return v;
  }
  const todayIn = $derived(points.length > 0 && today >= (points[0] as { date: string }).date && today <= (points[points.length - 1] as { date: string }).date);
  let cursor = $state<number | null>(null);
  let live = $state('');
  const cur = $derived(cursor === null ? null : points[cursor]);
  function key(e: KeyboardEvent) {
    if (!points.length) return;
    if (e.key === 'ArrowRight' || e.key === 'ArrowLeft' || e.key === 'Home' || e.key === 'End') {
      e.preventDefault();
      let i = cursor ?? Math.max(0, points.findIndex((p) => p.date >= today));
      if (e.key === 'ArrowRight') i = Math.min(points.length - 1, cursor === null ? i : i + 1);
      else if (e.key === 'ArrowLeft') i = Math.max(0, cursor === null ? i : i - 1);
      else if (e.key === 'Home') i = 0;
      else i = points.length - 1;
      cursor = i;
      const p = points[i] as { date: string; vested: number };
      live = `On ${fmtDate(p.date)}: ${fmtShares(p.vested)} vested, ${fmtShares(total - p.vested)} unvested`;
    }
  }
  let showTable = $state(false);
  const tableId = `vt-${Math.random().toString(36).slice(2, 7)}`;
</script>

<div bind:clientWidth={width} class="relative">
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <svg
    {width}
    {height}
    viewBox="0 0 {width} {height}"
    role="img"
    aria-label={label}
    tabindex="0"
    class="block rounded-sm outline-offset-2"
    onkeydown={key}
    onblur={() => (cursor = null)}
    onpointermove={(e) => {
      const x = e.offsetX;
      let best = 0;
      let bd = Infinity;
      points.forEach((p, i) => {
        const dd = Math.abs(sx(p.date) - x);
        if (dd < bd) {
          bd = dd;
          best = i;
        }
      });
      cursor = best;
    }}
    onpointerleave={() => (cursor = null)}
  >
    {#each yTicks as yt (yt)}
      <line x1={m.left} x2={m.left + pw} y1={sy(yt)} y2={sy(yt)} stroke="var(--color-viz-grid)" />
      {#if !compact}<text x={m.left - 8} y={sy(yt) + 3.5} text-anchor="end" class="num" font-size="10.5" fill="var(--color-viz-axis)">{fmtShares(yt)}</text>{/if}
    {/each}
    <path d={area} fill="var(--color-viz-1)" fill-opacity="0.16" />
    <path d={line} fill="none" stroke="var(--color-viz-1)" stroke-width="1.75" stroke-linejoin="round" />
    {#if cliffDate && points.length}
      <line x1={sx(cliffDate)} x2={sx(cliffDate)} y1={m.top} y2={m.top + ph} stroke="var(--color-warning)" stroke-dasharray="3 3" />
      <text x={sx(cliffDate) + 4} y={m.top + 9} font-size="10.5" fill="var(--color-warning)">Cliff</text>
    {/if}
    {#if todayIn}
      <line x1={sx(today)} x2={sx(today)} y1={m.top} y2={m.top + ph} stroke="var(--color-accent)" stroke-width="1.5" />
      <text x={Math.min(sx(today) + 4, width - 120)} y={m.top + ph - 6} class="num" font-size="10.5" fill="var(--color-accent)">Today: {fmtShares(vestedAt(today))}</text>
    {/if}
    {#each exercises as ex (ex.date + ex.quantity)}
      <circle cx={sx(ex.date)} cy={sy(vestedAt(ex.date))} r="4" fill="var(--color-surface-raised)" stroke="var(--color-text)" stroke-width="1.5" />
    {/each}
    {#if points.length}
      <text x={m.left} y={height - 6} class="num" font-size="10.5" fill="var(--color-viz-axis)">{fmtMonthYear((points[0] as { date: string }).date)}</text>
      <text x={m.left + pw} y={height - 6} text-anchor="end" class="num" font-size="10.5" fill="var(--color-viz-axis)">{fmtMonthYear((points[points.length - 1] as { date: string }).date)}</text>
    {/if}
    {#if cur}
      <line x1={sx(cur.date)} x2={sx(cur.date)} y1={m.top} y2={m.top + ph} stroke="var(--color-text-subtle)" stroke-dasharray="2 3" />
      <circle cx={sx(cur.date)} cy={sy(cur.vested)} r="3.5" fill="var(--color-viz-1)" stroke="var(--color-surface)" stroke-width="1.5" />
    {/if}
  </svg>
  {#if cur}
    <div class="pointer-events-none absolute top-1 z-10 rounded-sm border border-border bg-surface-raised px-2 py-1 text-xs shadow-md" style="left:{Math.min(sx(cur.date) + 8, width - 200)}px" aria-hidden="true">
      On {fmtDate(cur.date)}: <span class="num">{fmtShares(cur.vested)}</span> vested, <span class="num">{fmtShares(total - cur.vested)}</span> unvested
    </div>
  {/if}
  <p class="vh" aria-live="polite">{live}</p>
  {#if !compact}
    <button type="button" class="mt-1 text-xs font-medium text-accent hover:underline" aria-expanded={showTable} aria-controls={tableId} onclick={() => (showTable = !showTable)}>
      {showTable ? 'Hide' : 'Show'} data table
    </button>
    {#if showTable}
      <div id={tableId} class="mt-2 max-h-56 overflow-auto rounded-md border border-border">
        <table class="tbl dense">
          <caption class="vh">{label}</caption>
          <thead><tr><th scope="col">Date</th><th scope="col" class="r">Vested</th><th scope="col" class="r">Unvested</th></tr></thead>
          <tbody>
            {#each points as p (p.date)}
              <tr><td>{fmtDate(p.date)}</td><td class="r">{fmtShares(p.vested)}</td><td class="r">{fmtShares(total - p.vested)}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/if}
</div>
