<script lang="ts">
  import { money, date } from '../format';

  interface Point {
    date: string;
    gmv_cents: number;
    sample_spend_cents: number;
  }
  let { points, height = 220 }: { points: Point[]; height?: number } = $props();

  let width = $state(600);
  let active = $state<number | null>(null);
  const pad = { l: 56, r: 64, t: 12, b: 24 };

  const maxV = $derived(Math.max(1, ...points.map((p) => Math.max(p.gmv_cents, p.sample_spend_cents))));
  const niceMax = $derived(niceCeil(maxV));
  const ticks = $derived([0, 0.25, 0.5, 0.75, 1].map((f) => Math.round(niceMax * f)));
  const innerW = $derived(Math.max(10, width - pad.l - pad.r));
  const innerH = $derived(height - pad.t - pad.b);

  function niceCeil(v: number): number {
    const exp = Math.pow(10, Math.floor(Math.log10(v)));
    const f = v / exp;
    const nf = f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10;
    return nf * exp;
  }
  const x = (i: number) => pad.l + (points.length <= 1 ? innerW / 2 : (i / (points.length - 1)) * innerW);
  const y = (v: number) => pad.t + innerH - (v / niceMax) * innerH;

  const gmvLine = $derived(points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p.gmv_cents).toFixed(1)}`).join(''));
  const gmvArea = $derived(points.length ? `${gmvLine}L${x(points.length - 1)},${y(0)}L${x(0)},${y(0)}Z` : '');
  const spendLine = $derived(
    points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p.sample_spend_cents).toFixed(1)}`).join(''),
  );
  const total = $derived(points.reduce((s, p) => s + p.gmv_cents, 0));
  const summary = $derived(
    points.length
      ? `GMV by day, ${points.length} days from ${date(points[0]?.date)} to ${date(points.at(-1)?.date)}, latest ${money(points.at(-1)?.gmv_cents)}, sample spend shown dashed.`
      : 'GMV by day, no data.',
  );
  const lastP = $derived(points.at(-1));
  const activeP = $derived(active === null ? undefined : points[active]);

  function onKey(e: KeyboardEvent) {
    if (!points.length) return;
    if (e.key === 'ArrowRight') active = Math.min(points.length - 1, (active ?? -1) + 1);
    else if (e.key === 'ArrowLeft') active = Math.max(0, (active ?? points.length) - 1);
    else if (e.key === 'Escape') active = null;
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
  function onMove(e: PointerEvent) {
    const rect = (e.currentTarget as SVGElement).getBoundingClientRect();
    const px = e.clientX - rect.left - pad.l;
    const i = Math.round((px / innerW) * (points.length - 1));
    active = Math.max(0, Math.min(points.length - 1, i));
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class="relative" bind:clientWidth={width} tabindex="0" role="group" aria-label="GMV chart. Use left and right arrows to read values." onkeydown={onKey} onblur={() => (active = null)}>
  <svg {width} {height} role="img" aria-label={summary} onpointermove={onMove} onpointerleave={() => (active = null)}>
    {#each ticks as t (t)}
      <line x1={pad.l} x2={width - pad.r} y1={y(t)} y2={y(t)} stroke="var(--color-chart-grid)" stroke-width="1" />
      <text x={pad.l - 8} y={y(t) + 4} text-anchor="end" class="num" font-size="11" fill="var(--color-fg-muted)">{money(t)}</text>
    {/each}
    {#each points as p, i (p.date)}
      {#if i === 0 || i === points.length - 1 || i === Math.floor((points.length - 1) / 2)}
        <text x={x(i)} y={height - 6} text-anchor={i === 0 ? 'start' : i === points.length - 1 ? 'end' : 'middle'} class="num" font-size="11" fill="var(--color-fg-muted)">{date(p.date)}</text>
      {/if}
    {/each}
    <path d={gmvArea} fill="var(--color-chart-1)" fill-opacity="0.12" />
    <path d={spendLine} fill="none" stroke="var(--color-fg-muted)" stroke-width="1.5" stroke-dasharray="4 3" />
    <path d={gmvLine} fill="none" stroke="var(--color-chart-1)" stroke-width="2" stroke-linejoin="round" />
    {#if lastP}
      <circle cx={x(points.length - 1)} cy={y(lastP.gmv_cents)} r="3.5" fill="var(--color-chart-1)" />
      <text x={x(points.length - 1) + 8} y={y(lastP.gmv_cents) + 4} class="num" font-size="11" fill="var(--color-fg)">{money(lastP.gmv_cents)}</text>
    {/if}
    {#if active !== null && activeP}
      <line x1={x(active)} x2={x(active)} y1={pad.t} y2={pad.t + innerH} stroke="var(--color-border-strong)" />
      <circle cx={x(active)} cy={y(activeP.gmv_cents)} r="4" fill="var(--color-surface)" stroke="var(--color-chart-1)" stroke-width="2" />
    {/if}
  </svg>
  {#if active !== null && activeP}
    {@const p = activeP}
    <div
      class="pointer-events-none absolute top-1 rounded-md border border-border bg-surface-raised px-2.5 py-1.5 text-xs shadow-md"
      style:left="{Math.min(width - 170, Math.max(0, x(active) + 10))}px"
    >
      <div class="font-[550]">{date(p.date)}</div>
      <div class="num flex justify-between gap-4"><span class="text-fg-muted">GMV</span>{money(p.gmv_cents)}</div>
      <div class="num flex justify-between gap-4"><span class="text-fg-muted">Spend</span>{money(p.sample_spend_cents)}</div>
    </div>
  {/if}
  <table class="sr-only">
    <caption>GMV and sample spend by day, total GMV {money(total)}</caption>
    <thead><tr><th scope="col">Date</th><th scope="col">GMV</th><th scope="col">Sample spend</th></tr></thead>
    <tbody>
      {#each points as p (p.date)}<tr><td>{p.date}</td><td>{money(p.gmv_cents)}</td><td>{money(p.sample_spend_cents)}</td></tr>{/each}
    </tbody>
  </table>
</div>
