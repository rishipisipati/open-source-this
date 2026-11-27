<script lang="ts">
  // 7 daily points, 96x24, no axes; values come straight from the API.
  import { int } from '../format';
  let { values, label = 'Entered per day, last 7 days' }: { values: number[]; label?: string } = $props();
  const W = 96;
  const H = 24;
  const pts = $derived.by(() => {
    const max = Math.max(1, ...values);
    const step = values.length > 1 ? (W - 4) / (values.length - 1) : 0;
    return values.map((v, i) => [2 + i * step, H - 3 - (v / max) * (H - 6)] as const);
  });
</script>

<svg width={W} height={H} viewBox="0 0 {W} {H}" role="img" aria-label="{label}: {values.map((v) => int(v)).join(', ')}">
  {#if pts.length}
    <polyline points={pts.map((p) => p.join(',')).join(' ')} fill="none" class="stroke-chart-1" stroke-width="1.5" stroke-linejoin="round" />
    {@const last = pts[pts.length - 1]}
    {#if last}<circle cx={last[0]} cy={last[1]} r="2.2" class="fill-chart-1" />{/if}
  {/if}
</svg>
