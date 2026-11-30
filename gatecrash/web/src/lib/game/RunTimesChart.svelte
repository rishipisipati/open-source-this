<script lang="ts">
  import type { MedalTimes, RunPoint } from './chartTypes';
  import { MEDALS, MEDAL_NAME, runTime, shortTime } from './speedrun';
  import { motion } from '../stores/motion.svelte';
  // Run times over attempts (SVG). y axis reversed: up = faster. Dashed medal thresholds labelled by name.
  let { runs, medals, pbMs, bank }: { runs: RunPoint[]; medals: MedalTimes; pbMs: number | null; bank: string } = $props();
  const W = 640;
  const H = 220;
  const PAD = { l: 52, r: 104, t: 24, b: 30 };
  const uid = $props.id();
  let hover = $state<number | null>(null);

  const pts = $derived([...runs].sort((a, b) => a.attempt - b.attempt).slice(-20));
  const dom = $derived.by(() => {
    const vals = [...pts.map((p) => p.official_ms), medals.gold, medals.silver];
    const lo = Math.min(...vals, medals.diamond) * 0.95;
    const hi = Math.max(...vals) * 1.05;
    return [lo, hi] as const;
  });
  // faster (smaller) = higher on screen
  const y = (ms: number) => PAD.t + ((ms - dom[0]) / (dom[1] - dom[0])) * (H - PAD.t - PAD.b);
  const x = (i: number) => PAD.l + (pts.length <= 1 ? (W - PAD.l - PAD.r) / 2 : (i / (pts.length - 1)) * (W - PAD.l - PAD.r));
  const path = $derived(pts.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)} ${y(p.official_ms).toFixed(1)}`).join(''));
  const pbIdx = $derived(pts.findIndex((p) => p.official_ms === pbMs));
  const ticks = $derived.by(() => {
    const step = Math.max(5000, Math.ceil((dom[1] - dom[0]) / 4 / 5000) * 5000);
    const out: number[] = [];
    for (let t = Math.ceil(dom[0] / step) * step; t <= dom[1]; t += step) out.push(t);
    return out;
  });
  const summary = $derived(
    pts.length
      ? `Run times for ${bank}: ${pts.length} attempt${pts.length === 1 ? '' : 's'}, from ${shortTime(pts[0]!.official_ms)} down to ${shortTime(pts[pts.length - 1]!.official_ms)}, best ${shortTime(pbMs)}.`
      : `Run times for ${bank}: no attempts yet.`,
  );
</script>

<figure class="flex flex-col gap-1">
  <figcaption class="flex items-center justify-between text-xs text-ink-2"><span class="font-semibold text-ink">Run times</span><span>Faster is higher</span></figcaption>
  <svg viewBox="0 0 {W} {H}" class="w-full max-w-[720px]" role="img" aria-labelledby="{uid}-s" class:draw={!motion.reduced}>
    <title id="{uid}-s">{summary}</title>
    {#each ticks as t (t)}
      <line x1={PAD.l} x2={W - PAD.r} y1={y(t)} y2={y(t)} stroke="var(--u-line)" stroke-width="1" />
      <text x={PAD.l - 8} y={y(t) + 4} text-anchor="end" class="fill-ink-2 text-[11px]">{shortTime(t)}</text>
    {/each}
    {#each MEDALS as m (m)}
      {#if medals[m] >= dom[0] && medals[m] <= dom[1]}
        <line x1={PAD.l} x2={W - PAD.r} y1={y(medals[m])} y2={y(medals[m])} stroke="var(--medal-{m})" stroke-width="2" stroke-dasharray="6 4" />
        <text x={W - PAD.r + 6} y={y(medals[m]) + 4} class="fill-ink text-[11px] font-semibold">{MEDAL_NAME[m]} {shortTime(medals[m])}</text>
      {/if}
    {/each}
    <path d={path} fill="none" stroke="var(--u-chart-1)" stroke-width="2" stroke-linejoin="round" class="line" />
    {#each pts as p, i (p.ride_id)}
      {#if i === pbIdx}<circle cx={x(i)} cy={y(p.official_ms)} r="9" fill="none" stroke="var(--u-chart-1)" stroke-width="2" />{/if}
      <circle cx={x(i)} cy={y(p.official_ms)} r="5" fill="var(--u-chart-1)" stroke="var(--u-surface)" stroke-width="2" />
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <circle cx={x(i)} cy={y(p.official_ms)} r="14" fill="transparent" onmouseenter={() => (hover = i)} onmouseleave={() => (hover = null)} />
    {/each}
    {#if pbIdx >= 0}
      <text x={x(pbIdx)} y={y(pts[pbIdx]!.official_ms) + (y(pts[pbIdx]!.official_ms) < 50 ? 26 : -14)} text-anchor="end" dx="-4" class="fill-ink text-[12px] font-semibold">Best {shortTime(pbMs)}</text>
    {/if}
    {#if hover != null && pts[hover]}
      {@const p = pts[hover]!}
      <g transform="translate({Math.min(W - PAD.r - 120, x(hover) + 10)} {Math.max(PAD.t, y(p.official_ms) - 40)})" pointer-events="none">
        <rect width="120" height="36" rx="6" fill="var(--u-surface)" stroke="var(--u-line-strong)" />
        <text x="8" y="15" class="fill-ink-2 text-[11px]">Attempt {p.attempt}</text>
        <text x="8" y="30" class="fill-ink text-[12px] font-semibold">{runTime(p.official_ms)}{p.medal ? ` · ${MEDAL_NAME[p.medal]}` : ''}</text>
      </g>
    {/if}
    <text x={(PAD.l + W - PAD.r) / 2} y={H - 6} text-anchor="middle" class="fill-ink-2 text-[11px]">Attempt</text>
  </svg>
  <table class="sr-only">
    <caption>Run times for {bank}</caption>
    <thead><tr><th>Attempt</th><th>Time</th><th>Medal</th></tr></thead>
    <tbody>{#each pts as p (p.ride_id)}<tr><td>{p.attempt}</td><td>{runTime(p.official_ms)}</td><td>{p.medal ? MEDAL_NAME[p.medal] : 'None'}</td></tr>{/each}</tbody>
  </table>
</figure>

<style>
  .draw .line { stroke-dasharray: 2000; stroke-dashoffset: 2000; animation: draw 700ms ease-out forwards; }
  @keyframes draw { to { stroke-dashoffset: 0; } }
</style>
