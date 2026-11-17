<script lang="ts">
  import type { Visual } from '../api/types';
  let { visual, size = 'lg' }: { visual: Visual; size?: 'lg' | 'sm' } = $props();

  const label = $derived.by(() => {
    if (visual.kind === 'ten_frame') return `Ten-frame with ${visual.filled} dots`;
    if (visual.kind === 'fraction_bar') return `Bar in ${visual.parts} equal parts, ${visual.shaded} shaded`;
    return `Number line from ${visual.min} to ${visual.max}${visual.marked !== null ? `, a point is marked` : ''}`;
  });
  const maxW = $derived(size === 'lg' ? 'max-w-80' : 'max-w-60');

  // number line geometry
  const nl = $derived.by(() => {
    if (visual.kind !== 'number_line') return null;
    const { min, max, step } = visual;
    const W = 320;
    const x = (v: number) => 16 + ((v - min) / (max - min || 1)) * (W - 32);
    const ticks: number[] = [];
    const n = Math.min(40, Math.round((max - min) / (step || 1)));
    for (let i = 0; i <= n; i++) ticks.push(min + i * step);
    const labelEvery = Math.max(1, Math.ceil(ticks.length / 11));
    return { W, x, ticks, labelEvery };
  });
  function fmt(v: number) {
    return Number.isInteger(v) ? String(v) : String(Math.round(v * 100) / 100);
  }
</script>

<div class="mx-auto w-full {maxW}">
  {#if visual.kind === 'ten_frame'}
    {@const frames = visual.frames}
    <svg viewBox="0 0 {frames * 166 - 6} 68" role="img" aria-label={label} class="w-full">
      {#each Array(frames) as _, f (f)}
        {#each Array(10) as _, i (i)}
          {@const idx = f * 10 + i}
          <rect x={f * 166 + (i % 5) * 32 + 1} y={Math.floor(i / 5) * 33 + 1} width="31" height="32" rx="4" class="fill-surface stroke-border-strong" stroke-width="1.5" />
          {#if idx < visual.filled}<circle cx={f * 166 + (i % 5) * 32 + 16.5} cy={Math.floor(i / 5) * 33 + 17} r="10" class="fill-accent" />{/if}
        {/each}
      {/each}
    </svg>
  {:else if visual.kind === 'fraction_bar'}
    {@const parts = Math.max(1, visual.parts)}
    {@const w = 320 / parts}
    <svg viewBox="-2 -2 324 60" role="img" aria-label={label} class="w-full">
      {#each Array(parts) as _, i (i)}
        <rect x={i * w + 2} y="2" width={w - 4} height="52" rx="6" class={i < visual.shaded ? 'fill-accent stroke-accent' : 'fill-accent-soft stroke-accent'} stroke-width="2" />
      {/each}
    </svg>
  {:else if nl}
    <svg viewBox="0 0 {nl.W} 64" role="img" aria-label={label} class="w-full">
      <line x1="8" x2={nl.W - 8} y1="24" y2="24" class="stroke-text" stroke-width="2" />
      {#each nl.ticks as t, i (i)}
        <line x1={nl.x(t)} x2={nl.x(t)} y1="16" y2="32" class="stroke-text" stroke-width="1.5" />
        {#if i % nl.labelEvery === 0 || i === nl.ticks.length - 1}<text x={nl.x(t)} y="52" text-anchor="middle" class="fill-text font-display text-sm font-bold">{fmt(t)}</text>{/if}
      {/each}
      {#if visual.marked !== null}<circle cx={nl.x(visual.marked)} cy="24" r="7" class="fill-accent" />{/if}
    </svg>
  {/if}
</div>
