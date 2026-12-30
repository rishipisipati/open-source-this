<script lang="ts">
  // Stacked bars per quarter, one colour per channel; channel names written in the key.
  import { CHANNELS, type QuarterChannels } from '../lib/protocol';
  import { CHANNEL_LABEL } from '../lib/format';
  let { quarters, label, height = 160 }: { quarters: QuarterChannels[]; label: string; height?: number } = $props();
  let w = $state(480);
  const bottom = 22;
  const max = $derived(Math.max(1, ...quarters.map((q) => q.counts.reduce((a, b) => a + b, 0))));
  const slot = $derived(w / Math.max(1, quarters.length));
  const present = $derived(CHANNELS.filter((_, ci) => quarters.some((q) => q.counts[ci]! > 0)));
  function stack(q: QuarterChannels) {
    let acc = 0;
    return q.counts.map((c, ci) => {
      const h = ((height - bottom) * c) / max;
      const seg = { ci, y: height - bottom - acc - h, h };
      acc += h;
      return seg;
    });
  }
</script>

<div bind:clientWidth={w} class="w-full">
  <svg width={w} {height} role="img" aria-label={label} class="block max-w-full">
    {#each quarters as q, i (q.quarter)}
      {#each stack(q) as s (s.ci)}
        {#if s.h > 0}
          <rect x={slot * i + 1} y={s.y} width={Math.max(1, slot - 2)} height={s.h} class={`fill-${CHANNELS[s.ci]}`} />
        {/if}
      {/each}
      {#if q.quarter.endsWith('Q1') || i === 0}
        <text x={slot * i} y={height - 6} class="fill-muted text-xs">{q.quarter.slice(0, 4)}</text>
      {/if}
    {/each}
  </svg>
  <ul class="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted">
    {#each present as c (c)}
      <li class="flex items-center gap-1.5"><span class={`swatch bg-${c}`}></span>{CHANNEL_LABEL[c]}</li>
    {/each}
  </ul>
</div>

<style>
  .swatch { display: inline-block; width: 10px; height: 10px; border-radius: var(--radius-sm); }
</style>
