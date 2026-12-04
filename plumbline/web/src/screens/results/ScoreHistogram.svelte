<script lang="ts">
  import type { FormResults } from '../../lib/api/client';
  let { histogram, cut, length }: { histogram: FormResults['histogram']; cut: number; length: number } = $props();
  let W = $state(720);
  const H = 200;
  const L = 36;
  const B = 22;
  const max = $derived(Math.max(1, ...histogram.map((h) => h.count)));
  const bw = $derived((W - L - 8) / (length + 1));
  const x = (s: number) => L + s * bw;
  const ticks = $derived(Array.from({ length: Math.floor(length / 10) + 1 }, (_, i) => i * 10));
  const yTicks = $derived([0, Math.round(max / 2), max]);
  const passCount = $derived(histogram.filter((h) => h.score >= cut).reduce((a, h) => a + h.count, 0));
  const total = $derived(histogram.reduce((a, h) => a + h.count, 0));
</script>

<div class="flex flex-col gap-2" bind:clientWidth={W}>
  <svg width={W} height={H + B} viewBox="0 0 {W} {H + B}" class="block" role="img" aria-label="Score distribution from 0 to {length}. Cut score {cut}: {passCount} of {total} candidates at or above the cut.">
    <rect x={x(cut)} y="0" width={x(length + 1) - x(cut)} height={H} fill="var(--success-soft)" opacity="0.6" />
    {#each yTicks as t (t)}
      {@const y = H - (t / max) * (H - 10)}
      <line x1={L} x2={W - 8} y1={y} y2={y} stroke="var(--chart-grid)" />
      <text x={L - 6} y={y + 3} font-size="10" text-anchor="end" fill="var(--fg-muted)" font-family="var(--font-mono)">{t}</text>
    {/each}
    {#each histogram as h (h.score)}
      {#if h.count > 0}
        {@const bh = (h.count / max) * (H - 10)}
        <rect x={x(h.score) + 1} y={H - bh} width={Math.max(1, bw - 2)} height={bh} fill={h.score >= cut ? 'var(--chart-hist)' : 'var(--border-strong)'} rx="1" />
      {/if}
    {/each}
    <line x1={x(cut)} x2={x(cut)} y1="-2" y2={H} stroke="var(--chart-cut)" stroke-width="2" />
    <text x={x(cut) + 5} y="11" font-size="11" fill="var(--danger-fg)" font-weight="600">cut {cut}</text>
    {#each ticks as t (t)}
      <text x={x(t) + bw / 2} y={H + 15} font-size="10" text-anchor="middle" fill="var(--fg-muted)" font-family="var(--font-mono)">{t}</text>
    {/each}
  </svg>
  <div class="flex items-center gap-4 text-xs text-fg-muted">
    <span class="flex items-center gap-1.5"><span class="size-2.5 rounded-xs bg-chart-hist"></span>At or above cut (pass)</span>
    <span class="flex items-center gap-1.5"><span class="size-2.5 rounded-xs bg-border-strong"></span>Below cut</span>
    <span class="flex items-center gap-1.5"><span class="h-2.5 w-0.5 bg-chart-cut"></span>Cut score</span>
  </div>
  <table class="sr-only">
    <caption>Candidates per total score</caption>
    <thead><tr><th scope="col">Score</th><th scope="col">Candidates</th></tr></thead>
    <tbody>{#each histogram.filter((h) => h.count > 0) as h (h.score)}<tr><td>{h.score}</td><td>{h.count}</td></tr>{/each}</tbody>
  </table>
</div>
