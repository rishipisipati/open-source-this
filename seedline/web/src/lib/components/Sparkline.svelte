<script lang="ts">
  /** Tiny line chart. `series` values are integers from the API; null gaps are skipped. */
  interface Series {
    values: (number | null)[];
    dashed?: boolean;
    color?: string;
  }
  let { series, width = 80, height = 24, label }: { series: Series[]; width?: number; height?: number; label?: string } =
    $props();

  const all = $derived(series.flatMap((s) => s.values.filter((v): v is number => v !== null)));
  const min = $derived(all.length ? Math.min(...all) : 0);
  const max = $derived(all.length ? Math.max(...all) : 1);

  function path(values: (number | null)[]): string {
    const n = values.length;
    const span = max - min || 1;
    let d = '';
    let pen = false;
    values.forEach((v, i) => {
      if (v === null) {
        pen = false;
        return;
      }
      const x = n === 1 ? width / 2 : (i / (n - 1)) * (width - 4) + 2;
      const y = height - 3 - ((v - min) / span) * (height - 6);
      d += `${pen ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`;
      pen = true;
    });
    return d;
  }
  function last(values: (number | null)[]): [number, number] | null {
    const i = values.length - 1;
    const v = values[i];
    if (v === null || v === undefined) return null;
    const span = max - min || 1;
    return [values.length === 1 ? width / 2 : width - 2, height - 3 - ((v - min) / span) * (height - 6)];
  }
</script>

<svg {width} {height} viewBox="0 0 {width} {height}" role={label ? 'img' : undefined} aria-label={label} aria-hidden={label ? undefined : 'true'}>
  {#each series as s, i (i)}
    <path
      d={path(s.values)}
      fill="none"
      stroke={s.color ?? (s.dashed ? 'var(--color-fg-muted)' : 'var(--color-chart-1)')}
      stroke-width={s.dashed ? 1.25 : 2}
      stroke-dasharray={s.dashed ? '3 3' : undefined}
      stroke-linecap="round"
    />
    {#if !s.dashed}
      {@const p = last(s.values)}
      {#if p}<circle cx={p[0]} cy={p[1]} r="2.5" fill={s.color ?? 'var(--color-chart-1)'} />{/if}
    {/if}
  {/each}
</svg>
