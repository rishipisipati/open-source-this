<script lang="ts">
  // One monthly series, 2px line, year ticks, at most one marked month.
  import type { ChartUnit, MonthValue } from '../lib/protocol';
  import { month as fmtMonth, value } from '../lib/format';
  let {
    points,
    unit,
    label,
    marks = [],
    height = 180,
  }: {
    points: MonthValue[];
    unit: ChartUnit;
    label: string;
    marks?: { month: string; label: string }[];
    height?: number;
  } = $props();
  let w = $state(480);
  const left = 44;
  const right = 12;
  const top = 16;
  const bottom = 24;
  const max = $derived(Math.max(1, ...points.map((p) => p.value)));
  const x = (i: number) => left + ((w - left - right) * i) / Math.max(1, points.length - 1);
  const y = (v: number) => top + (height - top - bottom) * (1 - v / max);
  const path = $derived(points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p.value).toFixed(1)}`).join(''));
  const years = $derived.by(() => {
    const ys = points.map((p, i) => ({ i, y: p.month.slice(0, 4), m: p.month.slice(5, 7) })).filter((p) => p.m === '01' || p.i === 0);
    const maxTicks = w < 480 ? 6 : 10;
    const step = Math.ceil(ys.length / maxTicks);
    return ys.filter((_, k) => k % step === 0);
  });
  const mark = $derived.by(() => {
    const m = marks[0];
    if (!m) return null;
    const i = points.findIndex((p) => p.month === m.month);
    return i < 0 ? null : { i, label: m.label };
  });
</script>

<div bind:clientWidth={w} class="w-full">
  <svg width={w} {height} role="img" aria-label={label} class="block max-w-full overflow-visible">
    <line x1={left} x2={w - right} y1={height - bottom} y2={height - bottom} class="stroke-control" />
    <text x={left - 6} y={y(max) + 4} text-anchor="end" class="fill-muted tnum text-xs">{value(max, unit)}</text>
    <text x={left - 6} y={height - bottom} text-anchor="end" class="fill-muted tnum text-xs">0</text>
    {#each years as t (t.i)}
      <text x={x(t.i)} y={height - 6} text-anchor="middle" class="fill-muted text-xs">{t.y}</text>
    {/each}
    {#if mark}
      <line x1={x(mark.i)} x2={x(mark.i)} y1={top} y2={height - bottom} class="stroke-accent" stroke-dasharray="3 3" />
      <text x={Math.min(x(mark.i) + 4, w - 120)} y={top + 2} class="fill-accent text-xs">{mark.label}</text>
    {/if}
    <path d={path} class="stroke-mark" fill="none" stroke-width="2" stroke-linejoin="round" />
  </svg>
  <span class="sr-only">{points.length ? `${fmtMonth(points[0]?.month)} to ${fmtMonth(points[points.length - 1]?.month)}` : ''}</span>
</div>
