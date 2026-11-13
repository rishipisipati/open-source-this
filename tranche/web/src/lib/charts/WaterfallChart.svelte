<script lang="ts">
  /**
   * Signature B: exit waterfall breakpoint chart (components.md). Payout lines are exact
   * polylines through the engine's breakpoints (no smoothing); dashed rules + diamonds mark
   * breakpoints; the accent cursor follows the exit slider and can be dragged on the plot.
   */
  import { fill, niceTicks, type SeriesColor } from './series';
  import { fmtMoney, fmtMoneyAxis } from '../format';

  export interface WSeries {
    key: string;
    label: string;
    color: SeriesColor;
    /** Polyline vertices (exit value, payout), sorted by x, covering [0, xMax]. */
    points: { x: number; y: number }[];
  }
  export interface WBreakpoint {
    index: number;
    x: number;
    short: string;
    labels: string[];
    seriesKeys: string[];
  }

  interface Props {
    series: WSeries[];
    breakpoints: WBreakpoint[];
    xMax: number;
    cursor: number;
    yMode?: 'money' | 'pct';
    scale?: 'linear' | 'log';
    label: string;
    oncursor?: (x: number) => void;
    onsettle?: () => void;
    onbreakpoint?: (bp: WBreakpoint, el: Element) => void;
    activeBreakpoint?: number | null;
  }
  let { series, breakpoints, xMax, cursor, yMode = 'money', scale = 'linear', label, oncursor, onsettle, onbreakpoint, activeBreakpoint = null }: Props = $props();

  let width = $state(800);
  const height = 300;
  const m = { top: 46, right: 16, bottom: 26, left: 58 };
  const pw = $derived(Math.max(100, width - m.left - m.right));
  const ph = height - m.top - m.bottom;
  const xMinLog = $derived(Math.max(xMax / 1000, 100000));

  function sx(x: number): number {
    if (scale === 'log') {
      const v = Math.max(x, xMinLog);
      return m.left + ((Math.log(v) - Math.log(xMinLog)) / (Math.log(xMax) - Math.log(xMinLog))) * pw;
    }
    return m.left + (x / xMax) * pw;
  }
  function invx(px: number): number {
    const t = Math.min(1, Math.max(0, (px - m.left) / pw));
    if (scale === 'log') return Math.exp(Math.log(xMinLog) + t * (Math.log(xMax) - Math.log(xMinLog)));
    return t * xMax;
  }
  function interp(pts: { x: number; y: number }[], x: number): number {
    if (pts.length === 0) return 0;
    const first = pts[0] as { x: number; y: number };
    if (x <= first.x) return first.y;
    for (let i = 1; i < pts.length; i++) {
      const a = pts[i - 1] as { x: number; y: number };
      const b = pts[i] as { x: number; y: number };
      if (x <= b.x) return b.x === a.x ? b.y : a.y + ((x - a.x) * (b.y - a.y)) / (b.x - a.x);
    }
    return (pts[pts.length - 1] as { x: number; y: number }).y;
  }

  /** Display polylines: money mode uses vertices; % mode and log scale need samples. */
  const lines = $derived.by(() => {
    return series.map((s) => {
      let pts: { x: number; y: number }[];
      if (yMode === 'money' && scale === 'linear') pts = s.points.filter((p) => p.x <= xMax);
      else {
        const xs = new Set<number>(s.points.map((p) => p.x).filter((x) => x <= xMax));
        const lo = scale === 'log' ? xMinLog : xMax / 400;
        for (let i = 0; i <= 160; i++) {
          const t = i / 160;
          xs.add(scale === 'log' ? Math.exp(Math.log(lo) + t * (Math.log(xMax) - Math.log(lo))) : lo + t * (xMax - lo));
        }
        pts = [...xs]
          .filter((x) => x > 0 && (scale !== 'log' || x >= xMinLog))
          .sort((a, b) => a - b)
          .map((x) => ({ x, y: yMode === 'pct' ? interp(s.points, x) / x : interp(s.points, x) }));
      }
      return { s, pts };
    });
  });
  const yMax = $derived.by(() => {
    if (yMode === 'pct') return Math.min(1, Math.max(0.1, ...lines.flatMap((l) => l.pts.map((p) => p.y))) * 1.05);
    const mx = Math.max(1, ...lines.flatMap((l) => l.pts.map((p) => p.y)));
    const t = niceTicks(mx, 5);
    const last = t[t.length - 1] ?? mx;
    // niceTicks stops at or below the max; round the domain up to the next tick so lines stay inside.
    return last >= mx ? last : last + (t.length > 1 ? last - (t[t.length - 2] ?? 0) : mx);
  });
  const yTicks = $derived(yMode === 'pct' ? niceTicks(yMax, 4).filter((t) => t <= yMax + 1e-9) : niceTicks(yMax, 5));
  const xTicks = $derived.by(() => {
    if (scale === 'log') {
      const out: number[] = [];
      for (let e = Math.ceil(Math.log10(xMinLog)); 10 ** e <= xMax * 1.0001; e++) {
        for (const k of [1, 2, 5]) {
          const v = k * 10 ** e;
          if (v >= xMinLog && v <= xMax) out.push(v);
        }
      }
      return out;
    }
    return niceTicks(xMax, Math.max(3, Math.floor(pw / 110)));
  });
  function sy(y: number): number {
    return m.top + ph - (y / yMax) * ph;
  }
  function path(pts: { x: number; y: number }[]): string {
    return pts.map((p, i) => `${i ? 'L' : 'M'}${sx(p.x).toFixed(1)} ${sy(p.y).toFixed(1)}`).join(' ');
  }

  // Breakpoint label layout: two staggered rows, then numbered pins only.
  const bpLayout = $derived.by(() => {
    const rows: number[] = [-Infinity, -Infinity];
    return breakpoints
      .filter((b) => b.x > 0 && b.x <= xMax && (scale !== 'log' || b.x >= xMinLog))
      .map((b) => {
        const x = sx(b.x);
        const text = b.short;
        const w = text.length * 6.1 + 26;
        let row = -1;
        for (let r = 0; r < 2; r++) {
          if (x - 4 >= (rows[r] ?? 0) + 6 && x + w <= width) {
            row = r;
            rows[r] = x + w;
            break;
          }
        }
        return { b, x, row, text };
      });
  });
  const regions = $derived(
    [0, ...bpLayout.map((l) => l.x), sx(xMax)].reduce<{ x0: number; x1: number }[]>((acc, x, i, arr) => {
      if (i > 0 && i % 2 === 1) acc.push({ x0: arr[i - 1] as number, x1: x });
      return acc;
    }, []),
  );

  let hoverX = $state<number | null>(null);
  let dragging = false;
  const hoverVals = $derived.by(() => {
    if (hoverX === null) return [];
    const x = invx(hoverX);
    return series
      .map((s) => ({ s, y: interp(s.points, x) }))
      .sort((a, b) => b.y - a.y)
      .slice(0, 9);
  });
  function down(e: PointerEvent) {
    if (!oncursor) return;
    dragging = true;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    oncursor(invx(e.offsetX));
  }
  function move(e: PointerEvent) {
    hoverX = e.offsetX >= m.left && e.offsetX <= m.left + pw ? e.offsetX : null;
    if (dragging && oncursor) oncursor(invx(e.offsetX));
  }
  function up() {
    if (dragging) onsettle?.();
    dragging = false;
  }
  const cx = $derived(sx(Math.min(cursor, xMax)));
  const fmtY = (v: number) => (yMode === 'pct' ? `${Math.round(v * 100)}%` : fmtMoneyAxis(v));
</script>

<div class="relative" bind:clientWidth={width}>
  <svg {width} {height} viewBox="0 0 {width} {height}" role="img" aria-label={label} class="block select-none">
    <!-- regions -->
    {#each regions as r, i (i)}
      <rect x={r.x0} y={m.top} width={Math.max(0, r.x1 - r.x0)} height={ph} fill="var(--color-surface-sunken)" opacity="0.5" />
    {/each}
    <!-- grid + y axis -->
    {#each yTicks as t (t)}
      <line x1={m.left} x2={m.left + pw} y1={sy(t)} y2={sy(t)} stroke="var(--color-viz-grid)" />
      <text x={m.left - 8} y={sy(t) + 3.5} text-anchor="end" class="num" font-size="10.5" fill="var(--color-viz-axis)">{fmtY(t)}</text>
    {/each}
    {#each xTicks as t (t)}
      <text x={sx(t)} y={m.top + ph + 16} text-anchor="middle" class="num" font-size="10.5" fill="var(--color-viz-axis)">{fmtMoneyAxis(t)}</text>
    {/each}
    <line x1={m.left} x2={m.left + pw} y1={m.top + ph} y2={m.top + ph} stroke="var(--color-border-strong)" />

    <!-- breakpoints -->
    {#each bpLayout as l (l.b.index)}
      <line x1={l.x} x2={l.x} y1={m.top - (l.row === 1 ? 4 : 18)} y2={m.top + ph} stroke="var(--color-border-strong)" stroke-dasharray="3 3" />
      <!-- Pointer shortcut only: the breakpoint list beside the chart carries the keyboard/AT path. -->
      <g role="presentation" class="cursor-pointer" onclick={(e) => onbreakpoint?.(l.b, e.currentTarget as Element)}>
        <circle cx={l.x} cy={l.row === 1 ? m.top - 10 : m.top - 26} r="7.5" fill={activeBreakpoint === l.b.index ? 'var(--color-trace-soft)' : 'var(--color-surface-raised)'} stroke={activeBreakpoint === l.b.index ? 'var(--color-trace-line)' : 'var(--color-border-strong)'} />
        <text x={l.x} y={(l.row === 1 ? m.top - 10 : m.top - 26) + 3.5} text-anchor="middle" class="num" font-size="10" font-weight="600" fill={activeBreakpoint === l.b.index ? 'var(--color-trace)' : 'var(--color-text)'}>{l.b.index}</text>
        {#if l.row >= 0}
          <text x={l.x + 11} y={(l.row === 1 ? m.top - 10 : m.top - 26) + 3.5} class="num" font-size="10.5" fill="var(--color-text-muted)">{l.text}</text>
        {/if}
      </g>
    {/each}

    <!-- series -->
    {#each lines as { s, pts } (s.key)}
      <path d={path(pts)} fill="none" stroke={fill(s.color)} stroke-width="1.75" stroke-linejoin="round" stroke-linecap="round" />
    {/each}
    <!-- diamonds where breakpoints meet the affected holder's line -->
    {#each bpLayout as l (l.b.index)}
      {#each series.filter((s) => l.b.seriesKeys.includes(s.key)) as s (s.key)}
        {@const y = yMode === 'pct' ? interp(s.points, l.b.x) / Math.max(1, l.b.x) : interp(s.points, l.b.x)}
        <rect x={l.x - 3.5} y={sy(y) - 3.5} width="7" height="7" transform="rotate(45 {l.x} {sy(y)})" fill="var(--color-surface-raised)" stroke="var(--color-text)" stroke-width="1.5" />
      {/each}
    {/each}

    <!-- cursor -->
    <line x1={cx} x2={cx} y1={m.top} y2={m.top + ph} stroke="var(--color-accent)" stroke-width="1.5" />
    {#each series as s (s.key)}
      {@const y = yMode === 'pct' ? interp(s.points, cursor) / Math.max(1, cursor) : interp(s.points, cursor)}
      <circle cx={cx} cy={sy(y)} r="3.5" fill={fill(s.color)} stroke="var(--color-surface)" stroke-width="1.5" />
    {/each}

    <!-- hover crosshair -->
    {#if hoverX !== null}
      <line x1={hoverX} x2={hoverX} y1={m.top} y2={m.top + ph} stroke="var(--color-text-subtle)" stroke-dasharray="2 3" />
    {/if}

    <rect
      x={m.left}
      y={m.top}
      width={pw}
      height={ph}
      fill="transparent"
      role="presentation"
      class={oncursor ? 'cursor-ew-resize' : ''}
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointerleave={() => (hoverX = null)}
    />
  </svg>
  <!-- cursor flag on the x axis -->
  <span
    class="num pointer-events-none absolute rounded-[3px] bg-accent px-1.5 py-0.5 text-2xs font-medium text-accent-contrast"
    style="left:{Math.min(Math.max(cx, m.left + 30), width - 40)}px;top:{m.top + ph + 4}px;transform:translateX(-50%)"
    aria-hidden="true">{fmtMoneyAxis(cursor)}</span
  >
  {#if hoverX !== null && hoverVals.length}
    <div
      class="pointer-events-none absolute z-20 w-60 rounded-sm border border-border bg-surface-raised px-2.5 py-2 text-xs shadow-md"
      style="left:{hoverX + 252 > width ? hoverX - 252 : hoverX + 12}px;top:{m.top + 4}px"
      aria-hidden="true"
    >
      <p class="num mb-1 font-semibold">Exit {fmtMoney(String(Math.round(invx(hoverX))))}</p>
      {#each hoverVals as v (v.s.key)}
        <p class="flex items-center gap-1.5">
          <span class="swatch" style="background:{fill(v.s.color)}"></span>
          <span class="truncate">{v.s.label}</span>
          <span class="num ml-auto">{fmtMoney(v.y.toFixed(2), { dp: 2 })}</span>
        </p>
      {/each}
    </div>
  {/if}
</div>
