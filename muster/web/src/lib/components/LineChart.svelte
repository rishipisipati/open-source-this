<script lang="ts">
  import { timeSec, time as fmtTime } from '../format';

  interface Pt {
    ts: string;
    value: number | null;
    breached?: boolean;
  }
  let {
    points,
    color = 'cpu',
    threshold = null,
    label,
    title,
    height = 140,
    unit = '%',
    showDots = false
  }: {
    points: Pt[];
    color?: 'cpu' | 'mem' | 'disk' | 'threshold';
    threshold?: number | null;
    /** accessible summary for role=img */
    label: string;
    title?: string;
    height?: number;
    unit?: string;
    showDots?: boolean;
  } = $props();

  let width = $state(600);
  let hover = $state<number | null>(null);
  let showTable = $state(false);
  const m = { l: 34, r: 8, t: 8, b: 20 };

  const g = $derived.by(() => {
    const n = points.length;
    const iw = Math.max(10, width - m.l - m.r);
    const ih = height - m.t - m.b;
    const t0 = n ? Date.parse(points[0].ts) : 0;
    const t1 = n ? Date.parse(points[n - 1].ts) : 1;
    const span = Math.max(1, t1 - t0);
    const x = (ts: string) => m.l + (n <= 1 ? iw : ((Date.parse(ts) - t0) / span) * iw);
    const y = (v: number) => m.t + (1 - Math.min(100, Math.max(0, v)) / 100) * ih;
    const segs: { x: number; y: number }[][] = [];
    const gaps: { x0: number; x1: number }[] = [];
    let cur: { x: number; y: number }[] = [];
    let gapStart: number | null = null;
    points.forEach((p, i) => {
      if (p.value === null) {
        if (cur.length) segs.push(cur);
        cur = [];
        if (gapStart === null) gapStart = i === 0 ? x(p.ts) : x(points[i - 1].ts);
      } else {
        if (gapStart !== null) {
          gaps.push({ x0: gapStart, x1: x(p.ts) });
          gapStart = null;
        }
        cur.push({ x: x(p.ts), y: y(p.value) });
      }
    });
    if (cur.length) segs.push(cur);
    if (gapStart !== null && n) gaps.push({ x0: gapStart, x1: x(points[n - 1].ts) });
    const line = segs.map((s) => s.map((p, i) => `${i ? 'L' : 'M'}${p.x.toFixed(1)},${p.y.toFixed(1)}`).join('')).join('');
    const area = segs
      .filter((s) => s.length > 1)
      .map((s) => `M${s[0].x},${m.t + ih}` + s.map((p) => `L${p.x.toFixed(1)},${p.y.toFixed(1)}`).join('') + `L${s[s.length - 1].x},${m.t + ih}Z`)
      .join('');
    const ticks: { x: number; label: string; anchor: 'start' | 'middle' | 'end' }[] = [];
    if (n > 1) {
      const cand = [0, Math.floor((n - 1) / 2), n - 1];
      cand.forEach((i, k) => {
        const tx = x(points[i].ts);
        const anchor = k === 0 ? 'start' : k === 2 ? 'end' : 'middle';
        if (ticks.some((t) => Math.abs(t.x - tx) < 70)) {
          if (k === 2) ticks.splice(ticks.length - 1, 1, { x: tx, label: fmtTime(points[i].ts), anchor });
          return;
        }
        ticks.push({ x: tx, label: fmtTime(points[i].ts), anchor });
      });
      if (ticks.length === 1 && n > 1) ticks.unshift({ x: x(points[0].ts), label: fmtTime(points[0].ts), anchor: 'start' });
      if (ticks.length === 2 && Math.abs(ticks[0].x - ticks[1].x) < 70) ticks.shift();
    }
    return { x, y, iw, ih, line, area, gaps, ticks };
  });

  function move(e: PointerEvent) {
    const r = (e.currentTarget as SVGElement).getBoundingClientRect();
    const px = e.clientX - r.left;
    let best = -1;
    let bd = Infinity;
    points.forEach((p, i) => {
      const d = Math.abs(g.x(p.ts) - px);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    hover = best >= 0 ? best : null;
  }
  const hp = $derived(hover !== null ? points[hover] : null);
  const cssColor = $derived(color === 'threshold' ? 'var(--chart-threshold)' : `var(--chart-${color})`);
</script>

<figure class="chart">
  {#if title}
    <figcaption>
      <span class="t">{title}</span>
      {#if hp}<span class="readout mono">{timeSec(hp.ts)} · {hp.value === null ? 'offline' : `${hp.value.toFixed(1)}${unit}`}</span>{/if}
      <button type="button" class="tbl" aria-pressed={showTable} onclick={() => (showTable = !showTable)}>
        {showTable ? 'Hide data table' : 'View data table'}
      </button>
    </figcaption>
  {/if}
  <div class="wrap" bind:clientWidth={width}>
    <svg
      {width}
      {height}
      role="img"
      aria-label={label}
      style="--c: {cssColor}"
      onpointermove={move}
      onpointerleave={() => (hover = null)}
    >
      <defs>
        <pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
          <line x1="0" y1="0" x2="0" y2="6" stroke="var(--fg-subtle)" stroke-width="1" opacity="0.4" />
        </pattern>
      </defs>
      {#each [0, 50, 100] as v (v)}
        <line x1={m.l} x2={width - m.r} y1={g.y(v)} y2={g.y(v)} class="grid" />
        <text x={m.l - 6} y={g.y(v) + 3} class="ax" text-anchor="end">{v}{unit}</text>
      {/each}
      {#each g.ticks as t, i (i)}
        <text x={t.x} y={height - 4} class="ax" text-anchor={t.anchor}>{t.label}</text>
      {/each}
      {#each g.gaps as gp, i (i)}
        <rect x={gp.x0} y={m.t} width={Math.max(2, gp.x1 - gp.x0)} height={g.ih} fill="url(#hatch)" />
      {/each}
      {#if threshold !== null}
        <line x1={m.l} x2={width - m.r} y1={g.y(threshold)} y2={g.y(threshold)} class="thr" />
        <text x={m.l + 4} y={g.y(threshold) - 4} class="ax thr-l" text-anchor="start">{threshold}{unit}</text>
      {/if}
      {#if g.area}<path d={g.area} class="area" />{/if}
      {#if g.line}<path d={g.line} class="line" />{/if}
      {#if showDots}
        {#each points as p, i (i)}
          {#if p.value !== null}
            <circle cx={g.x(p.ts)} cy={g.y(p.value)} r={p.breached ? 4 : 2.5} class:breach={p.breached} class="pt" />
          {/if}
        {/each}
      {/if}
      {#if hp}
        <line x1={g.x(hp.ts)} x2={g.x(hp.ts)} y1={m.t} y2={m.t + g.ih} class="cross" />
        {#if hp.value !== null}<circle cx={g.x(hp.ts)} cy={g.y(hp.value)} r="3.5" class="hdot" />{/if}
      {/if}
    </svg>
  </div>
  {#if showTable}
    <div class="dt">
      <table class="mtable compact">
        <caption class="sr-only">{label}</caption>
        <thead><tr><th scope="col">Time</th><th scope="col" class="num">Value</th>{#if showDots}<th scope="col">Breached</th>{/if}</tr></thead>
        <tbody>
          {#each points as p, i (i)}
            <tr>
              <td class="mono">{timeSec(p.ts)}</td>
              <td class="num mono">{p.value === null ? 'offline' : `${p.value.toFixed(1)}${unit}`}</td>
              {#if showDots}<td>{p.breached ? 'yes' : 'no'}</td>{/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</figure>

<style>
  .chart { margin: 0; min-width: 0; }
  figcaption { display: flex; align-items: center; gap: 10px; margin-bottom: 6px; min-height: 20px; }
  .t { font-weight: 600; }
  .readout { color: var(--fg-muted); font-size: 12px; }
  .tbl { all: unset; cursor: pointer; margin-left: auto; color: var(--accent); font-size: var(--text-xs); }
  .tbl:hover { text-decoration: underline; }
  .tbl:focus-visible { outline: 2px solid var(--focus-ring); border-radius: 2px; }
  .wrap { width: 100%; }
  svg { display: block; touch-action: none; }
  .grid { stroke: var(--chart-grid); stroke-width: 1; }
  .ax { fill: var(--fg-subtle-text); font-size: 10px; font-family: var(--font-mono); }
  .thr { stroke: var(--chart-threshold); stroke-width: 1; stroke-dasharray: 4 3; }
  .thr-l { fill: var(--crit-fg); }
  .area { fill: var(--c); opacity: 0.12; }
  .line { fill: none; stroke: var(--c); stroke-width: 1.5; stroke-linejoin: round; }
  .pt { fill: var(--surface); stroke: var(--c); stroke-width: 1.5; }
  .pt.breach { fill: var(--crit); stroke: var(--surface); stroke-width: 1.5; }
  .cross { stroke: var(--fg-subtle); stroke-width: 1; }
  .hdot { fill: var(--c); stroke: var(--surface); stroke-width: 1.5; }
  .dt { max-height: 200px; overflow: auto; margin-top: 8px; border: 1px solid var(--line); border-radius: var(--radius-sm); }
</style>
