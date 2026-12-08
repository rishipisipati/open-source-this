<script lang="ts">
  import { clock, kfmt } from '../format';
  import { niceAxis, timeTicks, path, bandPaths } from '../chart';

  interface Props {
    title: string;
    subtitle?: string;
    summary: string;
    values: number[];
    startT: number;
    step: number;
    /** Benchmark band per game minute. */
    band?: { lo: (number | null)[]; mid: (number | null)[]; hi: (number | null)[] } | null;
    median?: number | null;
    color: string;
    yfmt?: (v: number) => string;
    dim?: boolean;
    liveEdge?: boolean;
  }
  let { title, subtitle, summary, values, startT, step, band = null, median = null, color, yfmt = kfmt, dim = false, liveEdge = true }: Props = $props();

  let W = $state(480);
  const HEIGHT = 200;
  const L = 44;
  const R = 14;
  const T = 10;
  const B = 24;

  const endT = $derived(Math.max(600, startT + (values.length - 1) * step));
  const xs = (tt: number) => L + (Math.max(0, tt) / endT) * (W - L - R);
  const axis = $derived.by(() => {
    let max = median ?? 0;
    for (const v of values) if (v > max) max = v;
    if (band) for (const v of band.hi) if (v !== null && v > max) max = v;
    return niceAxis(max * 1.05, 3);
  });
  const ys = (v: number) => T + (1 - v / axis.top) * (HEIGHT - T - B);

  const linePts = $derived.by(() => {
    const pts: [number, number | null][] = [];
    const stride = Math.max(1, Math.floor(values.length / Math.max(1, W)));
    for (let i = 0; i < values.length; i += stride) {
      const tt = startT + i * step;
      if (tt >= 0) pts.push([xs(tt), ys(values[i])]);
    }
    if (values.length) pts.push([xs(startT + (values.length - 1) * step), ys(values[values.length - 1])]);
    return pts;
  });
  const bandMins = $derived(band ? band.mid.map((_, m) => m * 60).filter((tt) => tt <= endT) : []);
  const bandD = $derived.by(() => {
    if (!band) return { areas: [] as string[], mid: '' };
    const bx = bandMins.map((tt) => xs(tt));
    const lo = bandMins.map((_, m) => (band.lo[m] === null ? null : ys(band.lo[m] as number)));
    const hi = bandMins.map((_, m) => (band.hi[m] === null ? null : ys(band.hi[m] as number)));
    const mid = bandMins.map((_, m) => (band.mid[m] === null ? null : ys(band.mid[m] as number)));
    return { areas: bandPaths(bx, lo, hi), mid: path(bx.map((x, i) => [x, mid[i]])) };
  });
  const ticks = $derived(timeTicks(endT, (W - L - R) / endT, 48));
  const last = $derived(linePts.length ? linePts[linePts.length - 1] : null);
</script>

<figure class="min-w-0 rounded-lg border border-line bg-surface p-4 {dim ? 'opacity-50' : ''}">
  <figcaption class="mb-2">
    <span class="font-semibold">{title}</span>
    {#if subtitle}<span class="ml-2 text-sm text-muted">{subtitle}</span>{/if}
  </figcaption>
  <div bind:clientWidth={W} role="img" aria-label={summary}>
    <svg width={W} height={HEIGHT} viewBox="0 0 {W} {HEIGHT}" class="block" aria-hidden="true">
      {#each axis.ticks as v (v)}
        <line x1={L} x2={W - R} y1={ys(v)} y2={ys(v)} stroke="var(--chart-grid)" />
        <text x={L - 6} y={ys(v) + 4} text-anchor="end" font-size="11" class="num-mono fill-muted">{yfmt(v)}</text>
      {/each}
      <line x1={L} x2={W - R} y1={ys(0)} y2={ys(0)} stroke="var(--chart-grid)" />
      {#each bandD.areas as d, i (i)}<path {d} fill="var(--chart-band)" />{/each}
      {#if bandD.mid}<path d={bandD.mid} fill="none" stroke="var(--chart-band-line)" stroke-dasharray="4 4" />{/if}
      {#if median !== null}
        <line x1={L} x2={W - R} y1={ys(median)} y2={ys(median)} stroke="var(--chart-axis)" stroke-dasharray="4 4" />
      {/if}
      <path d={path(linePts)} fill="none" stroke={color} stroke-width="2" stroke-linejoin="round" />
      {#if last && last[1] !== null && liveEdge}
        <circle cx={last[0]} cy={last[1]} r="6" fill={color} opacity="0.3" class="live-dot" />
        <circle cx={last[0]} cy={last[1]} r="3" fill={color} />
      {/if}
      {#each ticks as tt (tt)}
        <text x={xs(tt)} y={HEIGHT - 6} text-anchor={xs(tt) > W - R - 20 ? 'end' : 'middle'} font-size="11" class="num-mono fill-muted">{clock(tt)}</text>
      {/each}
    </svg>
  </div>
</figure>
