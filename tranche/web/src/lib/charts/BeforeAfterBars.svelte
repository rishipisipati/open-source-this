<script lang="ts">
  /**
   * Signature A: before/after stacked bars joined by "tranche bands" (components.md).
   * Redraws with no tween while sliders drag (--duration-chart: 0).
   */
  import { fill, type SeriesColor } from './series';

  export interface BARow {
    key: string;
    label: string;
    color: SeriesColor;
    before: number;
    after: number;
    beforeText: string;
    afterText: string;
    deltaText: string;
    sharesText?: string;
  }

  interface Props {
    rows: BARow[];
    label: string;
    selected?: string | null;
    onselect?: (key: string) => void;
    beforeLabel?: string;
    afterLabel?: string;
  }
  let { rows, label, selected = null, onselect, beforeLabel = 'Today', afterLabel = 'Post-close' }: Props = $props();

  let width = $state(720);
  const gutter = 84;
  const barH = 22;
  const yTop = 6;
  const yBot = 80;
  const height = 122;
  const uid = `ba${Math.random().toString(36).slice(2, 7)}`;
  const plotW = $derived(Math.max(100, width - gutter));
  const GAP = 1;

  interface Geo {
    r: BARow;
    bx0: number;
    bx1: number;
    ax0: number;
    ax1: number;
  }
  const geo = $derived.by(() => {
    let b = 0;
    let a = 0;
    const out: Geo[] = [];
    for (const r of rows) {
      const bx0 = gutter + b * plotW;
      b += r.before;
      const bx1 = gutter + b * plotW;
      const ax0 = gutter + a * plotW;
      a += r.after;
      const ax1 = gutter + a * plotW;
      out.push({ r, bx0, bx1, ax0, ax1 });
    }
    return out;
  });

  function band(g: Geo): string {
    const y0 = yTop + barH;
    const y1 = yBot;
    const m = (y0 + y1) / 2;
    return `M ${g.bx0} ${y0} C ${g.bx0} ${m}, ${g.ax0} ${m}, ${g.ax0} ${y1} L ${g.ax1} ${y1} C ${g.ax1} ${m}, ${g.bx1} ${m}, ${g.bx1} ${y0} Z`;
  }

  let hover = $state<{ g: Geo; x: number } | null>(null);
  const summary = $derived(`${label}. ` + rows.map((r) => `${r.label}: ${r.beforeText} to ${r.afterText} (${r.deltaText})`).join('; '));
  function textFill(c: SeriesColor): string {
    return c === 'pool' ? 'var(--color-text)' : 'var(--color-on-viz)';
  }
</script>

<div class="relative" bind:clientWidth={width}>
  <svg {width} {height} viewBox="0 0 {width} {height}" role="img" aria-label={summary} class="block overflow-visible">
    <defs>
      <pattern id="{uid}-hatch" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(135)">
        <rect width="5" height="5" fill="var(--color-viz-pool)" fill-opacity="0.35" />
        <rect width="1.5" height="5" fill="var(--color-viz-pool)" />
      </pattern>
    </defs>
    {#each [0, 0.25, 0.5, 0.75, 1] as q (q)}
      <line x1={gutter + q * plotW} x2={gutter + q * plotW} y1={yTop} y2={yBot + barH} stroke="var(--color-viz-grid)" stroke-width="1" />
      <text x={gutter + q * plotW} y={yBot + barH + 14} text-anchor={q === 0 ? 'start' : q === 1 ? 'end' : 'middle'} class="num" font-size="10.5" fill="var(--color-viz-axis)">{q * 100}%</text>
    {/each}
    <text x="0" y={yTop + 15} font-size="11" font-weight="600" letter-spacing="0.06em" fill="var(--color-text-muted)">{beforeLabel.toUpperCase()}</text>
    <text x="0" y={yBot + 15} font-size="11" font-weight="600" letter-spacing="0.06em" fill="var(--color-text-muted)">{afterLabel.toUpperCase()}</text>

    {#each geo as g (g.r.key)}
      {#if g.r.before > 0 && g.r.after > 0}
        <path d={band(g)} fill={fill(g.r.color, `${uid}-hatch`)} fill-opacity="var(--band)" style="fill-opacity:var(--band)" />
      {:else if g.r.after > 0}
        <rect x={g.ax0 + GAP / 2} y={yBot - 10} width={Math.max(0, g.ax1 - g.ax0 - GAP)} height="10" fill={fill(g.r.color, `${uid}-hatch`)} style="fill-opacity:var(--band)" />
      {/if}
    {/each}

    {#each geo as g (g.r.key)}
      {#if g.bx1 - g.bx0 > 0.5}
        <rect x={g.bx0 + GAP / 2} y={yTop} width={Math.max(0.5, g.bx1 - g.bx0 - GAP)} height={barH} rx="2" fill={fill(g.r.color, `${uid}-hatch`)} />
        {#if g.bx1 - g.bx0 >= 44}
          <text x={g.bx0 + 7} y={yTop + 15} class="num" font-size="11" font-weight="500" fill={textFill(g.r.color)}>{g.r.beforeText}</text>
        {/if}
      {/if}
      {#if g.ax1 - g.ax0 > 0.5}
        <rect
          x={g.ax0 + GAP / 2}
          y={yBot}
          width={Math.max(0.5, g.ax1 - g.ax0 - GAP)}
          height={barH}
          rx="2"
          fill={fill(g.r.color, `${uid}-hatch`)}
          stroke={selected === g.r.key ? 'var(--color-text)' : 'none'}
          stroke-width="1.5"
          class={onselect ? 'cursor-pointer' : ''}
          role="presentation"
          onmouseenter={() => (hover = { g, x: (g.ax0 + g.ax1) / 2 })}
          onmouseleave={() => (hover = null)}
          onclick={() => onselect?.(g.r.key)}
        />
        {#if g.ax1 - g.ax0 >= 44}
          <text x={g.ax0 + 7} y={yBot + 15} class="num pointer-events-none" font-size="11" font-weight="500" fill={textFill(g.r.color)}>{g.r.afterText}</text>
        {/if}
      {/if}
    {/each}
  </svg>
  {#if hover}
    <div
      class="pointer-events-none absolute z-20 rounded-sm border border-border bg-surface-raised px-2.5 py-2 text-xs shadow-md"
      style="left:{Math.min(Math.max(hover.x - 110, 0), width - 220)}px;top:{yBot + barH + 4}px;width:220px"
      aria-hidden="true"
    >
      <p class="font-semibold">{hover.g.r.label}</p>
      {#if hover.g.r.sharesText}<p class="num text-text-muted">{hover.g.r.sharesText}</p>{/if}
      <p class="num">{hover.g.r.beforeText} → {hover.g.r.afterText} <span class="text-text-muted">· {hover.g.r.deltaText}</span></p>
    </div>
  {/if}
</div>
