<script lang="ts">
  let {
    history,
    forecast = [],
    width = 120,
    height = 28,
    label,
    color = 'var(--u-ink-2)',
    highlightLast = false,
  }: {
    history: number[];
    forecast?: number[];
    width?: number;
    height?: number;
    label: string;
    color?: string;
    highlightLast?: boolean;
  } = $props();

  const all = $derived([...history, ...forecast]);
  const min = $derived(all.length ? Math.min(...all) : 0);
  const max = $derived(all.length ? Math.max(...all) : 1);
  const n = $derived(Math.max(all.length - 1, 1));
  const x = (i: number) => 1 + (i / n) * (width - 2);
  const y = (v: number) => (max === min ? height / 2 : 2 + (1 - (v - min) / (max - min)) * (height - 4));
  const hist = $derived(history.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(''));
  const fc = $derived(
    forecast.length && history.length
      ? [history[history.length - 1] as number, ...forecast]
          .map((v, i) => `${i ? 'L' : 'M'}${x(history.length - 1 + i).toFixed(1)},${y(v).toFixed(1)}`)
          .join('')
      : '',
  );
  const last = $derived(history.length ? { cx: x(history.length - 1), cy: y(history[history.length - 1] as number) } : null);
</script>

<svg {width} {height} viewBox="0 0 {width} {height}" role="img" aria-label={label} class="block overflow-visible">
  {#if history.length === 0}
    <line x1="0" x2={width} y1={height / 2} y2={height / 2} stroke="var(--u-line)" stroke-dasharray="2 3" />
  {/if}
  <path d={hist} fill="none" stroke={color} stroke-width="1.5" stroke-linejoin="round" />
  {#if fc}<path d={fc} fill="none" stroke={color} stroke-width="1.5" stroke-dasharray="3 2.5" opacity="0.7" />{/if}
  {#if last && (forecast.length || highlightLast)}<circle cx={last.cx} cy={last.cy} r="2.2" fill={highlightLast ? 'var(--u-accent)' : color} />{/if}
</svg>
