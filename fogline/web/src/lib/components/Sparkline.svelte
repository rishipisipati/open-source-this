<script lang="ts">
  import { path } from '../chart';
  let { values, width = 88, height = 24 }: { values: number[]; width?: number; height?: number } = $props();
  const lo = $derived(Math.min(...values));
  const hi = $derived(Math.max(...values));
  const xs = (i: number) => (values.length <= 1 ? width / 2 : 3 + (i / (values.length - 1)) * (width - 6));
  const ys = (v: number) => (hi === lo ? height / 2 : 3 + (1 - (v - lo) / (hi - lo)) * (height - 6));
</script>

<svg {width} {height} viewBox="0 0 {width} {height}" aria-hidden="true" class="block">
  {#if values.length}
    <path d={path(values.map((v, i) => [xs(i), ys(v)]))} fill="none" stroke="var(--chart-2)" stroke-width="1.5" />
    <circle cx={xs(values.length - 1)} cy={ys(values[values.length - 1])} r="2.5" fill="var(--chart-2)" />
  {/if}
</svg>
