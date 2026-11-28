<script lang="ts">
  import { motion } from '../stores/motion.svelte';

  // Rating trace (SVG). Ride results: x = gate number, dots show correct/wrong (shape + colour).
  // Progress: x = ride, no correctness dots. Band lo..hi = rating ± SE as reported by the API.
  export interface TracePoint {
    label: string;
    rating: number;
    lo: number;
    hi: number;
    correct?: boolean | null;
  }
  let {
    points,
    height = 220,
    title,
    xTitle = 'Gate',
  }: { points: TracePoint[]; height?: number; title: string; xTitle?: string } = $props();

  const W = 720;
  const PAD = { l: 44, r: 52, t: 14, b: 28 };
  const uid = $props.id();

  const yDomain = $derived.by(() => {
    if (points.length === 0) return [800, 1200] as const;
    let lo = Math.min(...points.map((p) => p.lo));
    let hi = Math.max(...points.map((p) => p.hi));
    lo = Math.max(200, Math.floor((lo - 50) / 200) * 200);
    hi = Math.min(1800, Math.ceil((hi + 50) / 200) * 200);
    if (hi - lo < 400) hi = Math.min(1800, lo + 400);
    return [lo, hi] as const;
  });
  const ticks = $derived.by(() => {
    const t: number[] = [];
    for (let v = yDomain[0]; v <= yDomain[1]; v += 200) t.push(v);
    return t;
  });
  const x = (i: number) => (points.length <= 1 ? (PAD.l + W - PAD.r) / 2 : PAD.l + (i * (W - PAD.l - PAD.r)) / (points.length - 1));
  const y = (v: number) => PAD.t + ((yDomain[1] - v) * (height - PAD.t - PAD.b)) / (yDomain[1] - yDomain[0]);
  const line = $derived(points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p.rating).toFixed(1)}`).join(''));
  const band = $derived(
    points.length
      ? points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p.hi).toFixed(1)}`).join('') +
          [...points].reverse().map((p, j) => `L${x(points.length - 1 - j).toFixed(1)},${y(p.lo).toFixed(1)}`).join('') +
          'Z'
      : '',
  );
  const xEvery = $derived(Math.max(1, Math.ceil(points.length / 10)));
  const last = $derived(points[points.length - 1]);
  const summary = $derived(
    points.length === 0
      ? `${title}: no data yet.`
      : `${title}: ${points.length} points, from ${points[0]?.rating} to ${last?.rating}, low ${Math.min(...points.map((p) => p.rating))}, high ${Math.max(...points.map((p) => p.rating))}.`,
  );
</script>

<figure class="m-0">
  <svg viewBox="0 0 {W} {height}" class="block h-auto w-full" role="img" aria-label={summary} aria-describedby="{uid}-t">
    {#each ticks as t (t)}
      <line x1={PAD.l} x2={W - PAD.r} y1={y(t)} y2={y(t)} stroke="var(--u-grid)" stroke-width="1" />
      <text x={PAD.l - 8} y={y(t) + 4} text-anchor="end" class="fill-ink-2 text-[11px]">{t}</text>
    {/each}
    {#each points as p, i (i)}
      {#if i % xEvery === 0 || i === points.length - 1}
        <text x={x(i)} y={height - 8} text-anchor="middle" class="fill-ink-2 text-[11px]">{p.label}</text>
      {/if}
    {/each}
    <path d={band} fill="var(--u-ghost)" opacity="0.9" />
    <path d={line} fill="none" stroke="var(--u-chart-1)" stroke-width="2" stroke-linejoin="round" pathLength="1" class:draw={!motion.reduced} />
    {#each points as p, i (i)}
      {#if p.correct === true}
        <circle cx={x(i)} cy={y(p.rating)} r="4" fill="var(--u-ok)" />
      {:else if p.correct === false}
        <circle cx={x(i)} cy={y(p.rating)} r="4.5" fill="var(--u-surface)" stroke="var(--u-danger)" stroke-width="1.5" />
        <path d="M{x(i) - 2},{y(p.rating) - 2}l4,4m0,-4l-4,4" stroke="var(--u-danger)" stroke-width="1.3" />
      {:else}
        <circle cx={x(i)} cy={y(p.rating)} r="3" fill="var(--u-chart-1)" />
      {/if}
    {/each}
    {#if last}
      <circle cx={x(points.length - 1)} cy={y(last.rating)} r="6" fill="none" stroke="var(--u-chart-1)" stroke-width="2" />
      <text x={x(points.length - 1) + 10} y={y(last.rating) + 4} class="fill-ink text-[12px] font-semibold">{last.rating}</text>
    {/if}
  </svg>
  <table id="{uid}-t" class="sr-only">
    <caption>{title}</caption>
    <thead><tr><th scope="col">{xTitle}</th><th scope="col">Rating</th><th scope="col">Range</th>{#if points.some((p) => p.correct != null)}<th scope="col">Answer</th>{/if}</tr></thead>
    <tbody>
      {#each points as p, i (i)}
        <tr><td>{p.label}</td><td>{p.rating}</td><td>{p.lo} to {p.hi}</td>{#if p.correct != null}<td>{p.correct ? 'Correct' : 'Missed'}</td>{/if}</tr>
      {/each}
    </tbody>
  </table>
</figure>

<style>
  .draw { stroke-dasharray: 1; stroke-dashoffset: 1; animation: draw 600ms var(--ease-out-quick) forwards; }
  @keyframes draw { to { stroke-dashoffset: 0; } }
</style>
