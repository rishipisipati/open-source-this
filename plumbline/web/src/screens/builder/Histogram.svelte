<script lang="ts">
  import type { Evaluation } from '../../lib/api/client';
  type Bin = Evaluation['difficulty']['bins'][number];
  let { bins, bandMin, bandMax }: { bins: Bin[]; bandMin: number; bandMax: number } = $props();
  const W = 300;
  const H = 92;
  const PAD = 12;
  const max = $derived(Math.max(1, ...bins.map((b) => b.count)));
  const x = (v: number) => PAD + v * (W - 2 * PAD);
  const bw = (W - 2 * PAD) / 10;
</script>

<svg viewBox="0 0 {W} {H + 18}" class="w-full" role="img" aria-label="Difficulty histogram of item p-values, ten bins from 0 to 1, target band {bandMin} to {bandMax}">
  <rect x={x(bandMin)} y="0" width={x(bandMax) - x(bandMin)} height={H} fill="var(--chart-hist-band)" />
  <line x1={PAD} x2={W - PAD} y1={H} y2={H} stroke="var(--border-strong)" />
  {#each bins as b, i (i)}
    {@const h = (b.count / max) * (H - 8)}
    {#if b.count > 0}
      <rect x={x(b.lo) + 2} y={H - h} width={bw - 4} height={h} fill="var(--chart-hist)" rx="1" />
    {/if}
  {/each}
  {#each [0, 0.2, 0.4, 0.6, 0.8, 1] as t (t)}
    <text x={x(t)} y={H + 14} font-size="10" text-anchor="middle" fill="var(--fg-muted)" font-family="var(--font-mono)">{t.toFixed(1)}</text>
  {/each}
</svg>
