<script lang="ts">
  let { values, tone, label }: { values: number[]; tone: string; label: string } = $props();
  const W = 64;
  const H = 22;
  const pts = $derived.by(() => {
    if (values.length < 2) return [] as [number, number][];
    const max = Math.max(...values);
    const min = Math.min(...values);
    const span = max - min || 1;
    return values.map(
      (v, i) =>
        [1 + (i * (W - 4)) / (values.length - 1), H - 3 - ((v - min) / span) * (H - 6)] as [number, number],
    );
  });
  const d = $derived(pts.map(([x, y], i) => `${i ? 'L' : 'M'}${x.toFixed(1)} ${y.toFixed(1)}`).join(''));
  const end = $derived(pts[pts.length - 1]);
</script>

{#if pts.length}
  <svg width={W} height={H} viewBox="0 0 {W} {H}" role="img" aria-label={label}>
    <path {d} fill="none" stroke="var(--h-{tone})" stroke-width="1.6" stroke-linejoin="round" />
    <circle cx={end[0]} cy={end[1]} r="2.2" fill="var(--h-{tone})" />
  </svg>
{/if}
