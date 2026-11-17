<script lang="ts">
  let { values }: { values: number[] } = $props();
  const W = 96;
  const H = 28;
  const pad = 4;
  const pts = $derived(values.slice(-8));
  const label = $derived.by(() => {
    if (pts.length === 0) return 'No screening scores yet';
    const a = pts[0] as number;
    const b = pts[pts.length - 1] as number;
    if (pts.length === 1) return `CS ${a}, 1 window`;
    const dir = b > a ? 'rising' : b < a ? 'falling' : 'flat';
    return `CS ${a} to ${b} over ${pts.length} windows, ${dir}`;
  });
  const coords = $derived.by(() => {
    if (pts.length === 0) return [] as [number, number][];
    const lo = Math.min(...pts);
    const hi = Math.max(...pts);
    const span = hi - lo || 1;
    const step = pts.length > 1 ? (W - pad * 2) / (pts.length - 1) : 0;
    return pts.map((v, i) => [pad + i * step + (pts.length === 1 ? (W - pad * 2) / 2 : 0), hi === lo ? H / 2 : H - pad - ((v - lo) / span) * (H - pad * 2)] as [number, number]);
  });
  const last = $derived(coords[coords.length - 1]);
</script>

{#if pts.length === 0}
  <span class="inline-flex items-center gap-2 text-muted" role="img" aria-label={label}>
    <svg width={W} height={H} viewBox="0 0 {W} {H}" aria-hidden="true">
      <line x1={pad} x2={W - pad} y1={H / 2} y2={H / 2} class="stroke-border-strong" stroke-width="1.5" stroke-dasharray="3 3" />
    </svg>
  </span>
{:else}
  <svg width={W} height={H} viewBox="0 0 {W} {H}" role="img" aria-label={label} class="overflow-visible">
    <line x1={pad} x2={W - pad} y1={H - 1} y2={H - 1} class="stroke-chart-grid" stroke-width="1" />
    {#if coords.length > 1}
      <polyline points={coords.map((c) => c.join(',')).join(' ')} fill="none" class="stroke-chart-screen" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round" />
    {/if}
    {#if last}<circle cx={last[0]} cy={last[1]} r="3" class="fill-chart-screen" />{/if}
  </svg>
{/if}
