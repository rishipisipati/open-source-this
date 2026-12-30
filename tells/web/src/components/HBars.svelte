<script lang="ts">
  // Horizontal bars: label left, bar, value at the bar end. Good for long labels and phones.
  import type { Bar, ChartUnit } from '../lib/protocol';
  import { value } from '../lib/format';
  let { bars, unit, label }: { bars: Bar[]; unit: ChartUnit; label: string } = $props();
  const max = $derived(Math.max(1, ...bars.map((b) => b.value)));
</script>

<div role="img" aria-label={label} class="grid gap-2">
  {#each bars as b, i (i)}
    <div class="hbar" aria-hidden="true">
      <span class="truncate text-sm">{b.label}</span>
      <span class="track">
        <span class={['fill', !b.highlight && bars.some((x) => x.highlight) && 'dim']} style:width="{(100 * b.value) / max}%"></span>
      </span>
      <span class="tnum text-right text-sm font-semibold">{value(b.value, unit)}</span>
    </div>
  {/each}
</div>

<style>
  .hbar { display: grid; grid-template-columns: minmax(6rem, 11rem) 1fr 4.5rem; gap: 0.75rem; align-items: center; }
  .track { display: block; height: 14px; }
  .fill { display: block; height: 100%; background: var(--color-mark); border-radius: var(--radius-sm); min-width: 1px; }
  .dim { opacity: 0.55; }
  @media (max-width: 39.99rem) { .hbar { grid-template-columns: minmax(5rem, 8rem) 1fr 3.5rem; gap: 0.5rem; } }
</style>
