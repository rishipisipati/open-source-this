<script lang="ts">
  // Vertical bars with direct value labels. Optional single reference line (e.g. "half").
  import type { Bar, ChartUnit } from '../lib/protocol';
  import { value } from '../lib/format';
  let {
    bars,
    unit,
    label,
    reference = null,
    height = 200,
  }: {
    bars: Bar[];
    unit: ChartUnit;
    label: string;
    reference?: { value: number; label: string } | null;
    height?: number;
  } = $props();
  let w = $state(480);
  const top = 24;
  const bottom = 28;
  const max = $derived(Math.max(1, ...bars.map((b) => b.value), reference?.value ?? 0));
  const slot = $derived((w - (reference ? 40 : 0)) / Math.max(1, bars.length));
  const bw = $derived(Math.min(72, slot * 0.6));
  const y = (v: number) => top + (height - top - bottom) * (1 - v / max);
</script>

<div bind:clientWidth={w} class="w-full">
  <svg width={w} {height} role="img" aria-label={label} class="block max-w-full overflow-visible">
    {#if reference}
      <line x1="0" x2={w - 36} y1={y(reference.value)} y2={y(reference.value)} class="stroke-control" stroke-dasharray="3 4" />
      <text x={w - 32} y={y(reference.value) + 4} class="fill-muted text-xs">{reference.label}</text>
    {/if}
    {#each bars as b, i (i)}
      {const x = $derived(slot * i + (slot - bw) / 2)}
      <rect x={x} y={y(b.value)} width={bw} height={Math.max(0, height - bottom - y(b.value))} rx="2" class={b.highlight ? 'fill-mark' : 'fill-mark opacity-60'} />
      <text x={x + bw / 2} y={y(b.value) - 6} text-anchor="middle" class="fill-ink tnum text-xs font-semibold">{value(b.value, unit)}</text>
      <text x={x + bw / 2} y={height - 8} text-anchor="middle" class="fill-muted text-xs">{b.label.length > 22 ? b.label.slice(0, 21) + '…' : b.label}</text>
    {/each}
  </svg>
</div>
