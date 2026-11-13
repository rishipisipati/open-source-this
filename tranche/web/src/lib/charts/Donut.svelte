<script lang="ts">
  /** 180 px donut (Overview): 22 px ring, 1.5 px surface gaps, from 12 o'clock clockwise, pool hatched. */
  import { fill, type Segment } from './series';

  interface Props {
    segments: Segment[];
    centerValue: string;
    centerLabel: string;
    label: string;
    active?: string | null;
    size?: number;
  }
  let { segments, centerValue, centerLabel, label, active = $bindable(null), size = 180 }: Props = $props();
  const R = $derived(size / 2);
  const ring = 22;
  const r0 = $derived(R - ring);
  const uid = `d${Math.random().toString(36).slice(2, 7)}`;

  function arc(a0: number, a1: number): string {
    const large = a1 - a0 > Math.PI ? 1 : 0;
    const p = (r: number, a: number) => `${(R + r * Math.sin(a)).toFixed(2)} ${(R - r * Math.cos(a)).toFixed(2)}`;
    return `M ${p(R, a0)} A ${R} ${R} 0 ${large} 1 ${p(R, a1)} L ${p(r0, a1)} A ${r0} ${r0} 0 ${large} 0 ${p(r0, a0)} Z`;
  }
  const arcs = $derived.by(() => {
    let a = 0;
    const segs = segments.filter((s) => s.frac > 0);
    const gap = segs.length > 1 ? 0.012 : 0;
    return segs.map((s) => {
      const a0 = a;
      a += s.frac * Math.PI * 2;
      return { s, d: arc(a0 + gap / 2, Math.max(a0 + gap / 2 + 0.001, a - gap / 2)) };
    });
  });
  const shown = $derived(segments.find((s) => s.key === active) ?? null);
  const summary = $derived(`${label}: ` + segments.map((s) => `${s.label} ${s.valueText}`).join(', '));
</script>

<svg width={size} height={size} viewBox="0 0 {size} {size}" role="img" aria-label={summary} class="shrink-0 overflow-visible">
  <defs>
    <pattern id="{uid}-hatch" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(135)">
      <rect width="5" height="5" fill="var(--color-viz-pool)" fill-opacity="0.35" />
      <rect width="1.5" height="5" fill="var(--color-viz-pool)" />
    </pattern>
  </defs>
  {#each arcs as { s, d } (s.key)}
    <path
      {d}
      fill={fill(s.color, `${uid}-hatch`)}
      stroke={active === s.key ? 'var(--color-text)' : 'none'}
      stroke-width="1.5"
      opacity={active && active !== s.key ? 0.45 : 1}
      class="transition-opacity duration-[var(--duration-fast)]"
      role="presentation"
      onmouseenter={() => (active = s.key)}
      onmouseleave={() => (active = null)}
    />
  {/each}
  <text x={R} y={R - 2} text-anchor="middle" class="num" font-size="20" font-weight="500" fill="var(--color-text)" letter-spacing="-0.03em">{shown ? shown.valueText : centerValue}</text>
  <text x={R} y={R + 16} text-anchor="middle" font-size="10.5" font-weight="600" letter-spacing="0.06em" fill="var(--color-text-muted)">{(shown ? shown.label : centerLabel).toUpperCase().slice(0, 22)}</text>
</svg>
