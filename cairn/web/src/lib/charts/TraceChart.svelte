<script lang="ts">
  import type { Trace, TraceStep } from '../api/types';
  import { fmtTheta } from '../format';
  import { linear, niceTicks } from './scale';

  interface Props {
    steps: TraceStep[];
    engine: Trace['engine'] | null;
    /** Show steps up to this count (replay scrubber); defaults to all. */
    upto?: number;
    stopped?: boolean;
    hovered?: number | null;
    height?: number;
    pulse?: boolean;
  }
  let { steps, engine, upto, stopped = false, hovered = $bindable(null), height = 220, pulse = true }: Props = $props();

  let width = $state(360);
  const M = { top: 10, right: 14, bottom: 26, left: 30 };
  const shown = $derived(upto === undefined ? steps : steps.slice(0, upto));
  const n = $derived(shown.length);
  const xMax = $derived.by(() => {
    const all = steps.length;
    const want = Math.max(engine?.min_items ?? 6, all + 3);
    const cap = Math.max(engine?.max_items ?? 30, all);
    const raw = Math.min(cap, want);
    const step = raw <= 12 ? 3 : 5;
    return Math.ceil(raw / step) * step;
  });
  const xStep = $derived(xMax <= 12 ? 3 : 5);
  const start = $derived({ theta: engine?.start_theta ?? 0, se: engine?.prior_sd ?? 1 });
  const yDomain = $derived.by(() => {
    const vs: number[] = [start.theta - Math.min(start.se, 1.2), start.theta + Math.min(start.se, 1.2)];
    for (const s of steps) vs.push(s.theta_after - s.se_after, s.theta_after + s.se_after, s.b);
    const lo = Math.max(-4, Math.floor(Math.min(...vs)));
    let hi = Math.min(4, Math.ceil(Math.max(...vs)));
    if (hi - lo < 3) hi = Math.min(4, lo + 3);
    return [lo, hi] as const;
  });
  const x = $derived(linear(0, xMax, M.left, width - M.right));
  const y = $derived(linear(yDomain[0], yDomain[1], height - M.bottom, M.top));
  const series = $derived([{ seq: 0, theta: start.theta, se: start.se }, ...shown.map((s) => ({ seq: s.seq, theta: s.theta_after, se: s.se_after }))]);
  const line = $derived(series.map((p) => `${x(p.seq).toFixed(1)},${y(p.theta).toFixed(1)}`).join(' '));
  const band = $derived(
    [...series.map((p) => `${x(p.seq).toFixed(1)},${y(Math.min(4, p.theta + p.se)).toFixed(1)}`), ...[...series].reverse().map((p) => `${x(p.seq).toFixed(1)},${y(Math.max(-4, p.theta - p.se)).toFixed(1)}`)].join(' '),
  );
  const last = $derived(shown[shown.length - 1]);
  const summary = $derived(
    n === 0
      ? `Ability trace chart. No answers yet; starting estimate θ ${fmtTheta(start.theta)}, SE ${start.se.toFixed(2)}.`
      : `Ability trace chart over ${n} items. θ estimate moved from ${fmtTheta(start.theta)} to ${fmtTheta(last?.theta_after)}; SE narrowed from ${start.se.toFixed(2)} to ${last?.se_after.toFixed(2)}.`,
  );
</script>

<div bind:clientWidth={width} class="w-full">
  <svg {width} {height} viewBox="0 0 {width} {height}" role="img" aria-label={summary} class="block overflow-visible">
    {#each niceTicks(yDomain[0], yDomain[1], 1) as v (v)}
      <line x1={M.left} x2={width - M.right} y1={y(v)} y2={y(v)} class="stroke-chart-grid" stroke-width="1" />
      <text x={M.left - 8} y={y(v) + 4} text-anchor="end" class="fill-muted font-mono text-xs">{v < 0 ? `−${-v}` : v}</text>
    {/each}
    {#each niceTicks(0, xMax, xStep) as v (v)}
      <text x={x(v)} y={height - 6} text-anchor="middle" class="fill-muted font-mono text-xs">{v}</text>
    {/each}
    <polygon points={band} class="fill-chart-se" />
    <polyline points={line} fill="none" class="stroke-chart-screen" stroke-width="2" stroke-linejoin="round" />
    {#each shown as s (s.seq)}
      <line x1={x(s.seq) - 5} x2={x(s.seq) + 5} y1={y(s.b)} y2={y(s.b)} class="stroke-muted" stroke-width="1.5" />
    {/each}
    {#each shown as s, i (s.seq)}
      {@const cx = x(s.seq)}
      {@const cy = y(s.theta_after)}
      {@const isLast = i === shown.length - 1}
      {#if isLast && !stopped && pulse}<circle {cx} {cy} r="6" fill="none" class="stroke-chart-screen ring-pulse" stroke-width="2" />{/if}
      {#if isLast}<circle {cx} {cy} r="8" fill="none" class="stroke-chart-screen" stroke-width="1.5" opacity="0.7" />{/if}
      <circle
        {cx}
        {cy}
        r={hovered === s.seq ? 5.5 : 4}
        class="{s.correct ? 'fill-correct' : 'fill-incorrect'} stroke-surface"
        stroke-width="1.5"
        role="presentation"
        onpointerenter={() => (hovered = s.seq)}
        onpointerleave={() => (hovered = null)}
      />
      {#if hovered === s.seq}<circle {cx} {cy} r="9" fill="none" class="stroke-focus" stroke-width="2" />{/if}
      {#if isLast && stopped}
        <g transform="translate({cx + 2},{cy - 30})" class="text-text" aria-hidden="true">
          <line x1="0" x2="0" y1="0" y2="22" stroke="currentColor" stroke-width="1.5" />
          <path d="M0 0h12l-3 4 3 4H0z" class="fill-accent" />
        </g>
      {/if}
    {/each}
  </svg>
  <div class="mt-1 flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted" aria-hidden="true">
    <span class="inline-flex items-center gap-1.5"><span class="inline-block h-2 w-4 rounded-xs bg-chart-se"><span class="mt-0.75 block h-0.5 bg-chart-screen"></span></span>θ ± SE</span>
    <span class="inline-flex items-center gap-1.5"><span class="inline-block h-0.5 w-3 bg-muted"></span>item b</span>
    <span class="inline-flex items-center gap-1.5"><span class="size-2 rounded-pill bg-correct"></span>correct</span>
    <span class="inline-flex items-center gap-1.5"><span class="size-2 rounded-pill bg-incorrect"></span>incorrect</span>
  </div>
</div>
