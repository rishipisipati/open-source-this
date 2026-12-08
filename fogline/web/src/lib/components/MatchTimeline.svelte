<script lang="ts">
  import type { S } from '../api/client';
  import type { Moment } from '../moments';
  import { clock, int, dec1, kfmt, plural } from '../format';
  import { niceAxis, timeTicks, clamp, path, bandPaths } from '../chart';

  interface Props {
    series: S['MatchSeries'];
    moments: Moment[];
    t: number;
    selected: number | null;
    valuetext: string;
    onscrub: (t: number) => void;
    onpick: (i: number) => void;
  }
  let { series, moments, t, selected, valuetext, onscrub, onpick }: Props = $props();

  let W = $state(960);
  const narrow = $derived(W < 640);
  const GUTTER = $derived(narrow ? 84 : 132);
  const RIGHT = 16;
  const TOP = 30;
  const H = { nw: 168, lh: 72, deaths: 40, items: 56, moments: 44 };
  const Y = {
    nw: TOP,
    lh: TOP + H.nw,
    deaths: TOP + H.nw + H.lh,
    items: TOP + H.nw + H.lh + H.deaths,
    moments: TOP + H.nw + H.lh + H.deaths + H.items,
  };
  const BOTTOM = Y.moments + H.moments;
  const HEIGHT = BOTTOM + 28;

  const dur = $derived(Math.max(1, series.duration_s));
  const X0 = $derived(GUTTER);
  const X1 = $derived(Math.max(GUTTER + 40, W - RIGHT));
  const pxs = $derived((X1 - X0) / dur);
  const x = (tt: number) => X0 + clamp(tt, 0, dur) * pxs;
  const tAt = (px: number) => Math.round(clamp((px - X0) / pxs, 0, dur));

  // Series lookups (values straight from the API).
  const n = $derived(series.net_worth.length);
  function idx(tt: number) {
    return clamp(Math.round((tt - series.start_t) / series.step_s), 0, Math.max(0, n - 1));
  }
  const nwAt = (tt: number) => series.net_worth[idx(tt)] ?? null;
  const lhAt = (tt: number) => series.lh_per_min[idx(tt)] ?? null;

  const band = $derived(series.benchmark.band);
  const bandMinutes = $derived(band ? band.nw_median.map((_, m) => m * 60).filter((tt) => tt <= dur) : []);

  const nwAxis = $derived.by(() => {
    let max = 0;
    for (const v of series.net_worth) if (v > max) max = v;
    if (band) for (const v of band.nw_p75) if (v !== null && v > max) max = v;
    return niceAxis(max * 1.04, 3);
  });
  const yNW = (v: number) => Y.nw + 10 + (1 - v / nwAxis.top) * (H.nw - 18);

  const lhMedian = $derived(series.benchmark.lh_per_min_median);
  const lhTop = $derived.by(() => {
    let max = lhMedian ?? 0;
    for (const v of series.lh_per_min) if (v > max) max = v;
    return Math.max(1, max * 1.15);
  });
  const yLH = (v: number) => Y.lh + 8 + (1 - v / lhTop) * (H.lh - 16);

  // Downsample to about two points per pixel.
  function linePoints(arr: number[], yf: (v: number) => number): [number, number | null][] {
    const pts: [number, number | null][] = [];
    const stride = Math.max(1, Math.floor(arr.length / Math.max(1, (X1 - X0) * 2)));
    for (let i = 0; i < arr.length; i += stride) {
      const tt = series.start_t + i * series.step_s;
      if (tt < 0 || tt > dur) continue;
      pts.push([x(tt), yf(arr[i])]);
    }
    const last = arr.length - 1;
    const tl = series.start_t + last * series.step_s;
    if (last >= 0 && tl >= 0 && tl <= dur) pts.push([x(tl), yf(arr[last])]);
    return pts;
  }
  const nwPath = $derived(path(linePoints(series.net_worth, yNW)));
  const lhPath = $derived(path(linePoints(series.lh_per_min, yLH)));
  const bandShapes = $derived.by(() => {
    if (!band) return { areas: [] as string[], lo: '', hi: '', median: '' };
    const xs = bandMinutes.map((tt) => x(tt));
    const lo = bandMinutes.map((_, m) => (band.nw_p25[m] === null ? null : yNW(band.nw_p25[m] as number)));
    const hi = bandMinutes.map((_, m) => (band.nw_p75[m] === null ? null : yNW(band.nw_p75[m] as number)));
    const md = bandMinutes.map((_, m) => (band.nw_median[m] === null ? null : yNW(band.nw_median[m] as number)));
    return {
      areas: bandPaths(xs, lo, hi),
      lo: path(xs.map((xx, i) => [xx, lo[i]])),
      hi: path(xs.map((xx, i) => [xx, hi[i]])),
      median: path(xs.map((xx, i) => [xx, md[i]])),
    };
  });

  const ticks = $derived(timeTicks(dur, pxs, narrow ? 44 : 52));

  // Moments lane: greedy stacking into rows when spans overlap.
  const MOMENT_COLOR = { warn: 'var(--warn)', bad: 'var(--bad)', info: 'var(--info)' } as const;
  const bars = $derived.by(() => {
    const rowsEnd: number[] = [];
    const order = moments.map((m, i) => ({ m, i })).sort((a, b) => a.m.start_t - b.m.start_t);
    const out: { i: number; row: number; x: number; w: number; color: string }[] = [];
    for (const { m, i } of order) {
      const x0 = x(m.start_t);
      const x1 = Math.max(x(m.end_t), x0 + 4);
      let row = rowsEnd.findIndex((end) => end + 2 <= x0);
      if (row === -1) row = Math.min(rowsEnd.length, 1);
      rowsEnd[row] = Math.max(rowsEnd[row] ?? 0, x1);
      out.push({ i, row, x: x0, w: x1 - x0, color: MOMENT_COLOR[m.severity] });
    }
    return out;
  });
  const sel = $derived(selected !== null ? moments[selected] : null);

  // Items lane labels: spaced > 64 px from both neighbours and cost >= 500, plus the hovered one.
  const itemMarks = $derived.by(() => {
    const its = series.items.filter((it) => it.t >= 0 && it.t <= dur).sort((a, b) => a.t - b.t);
    const xs = its.map((it) => x(it.t));
    let alt = 0;
    return its.map((it, i) => {
      const gapL = i === 0 ? Infinity : xs[i] - xs[i - 1];
      const gapR = i === its.length - 1 ? Infinity : xs[i + 1] - xs[i];
      const spaced = it.cost >= 500 && gapL > 64 && gapR > 64;
      return { it, x: xs[i], spaced, row: spaced ? alt++ % 2 : 0 };
    });
  });

  // Hover (pointer only; keyboard readout is the snapshot panel).
  let hoverX = $state<number | null>(null);
  const hoverT = $derived(hoverX === null ? null : tAt(hoverX));
  const hoverItem = $derived.by(() => {
    if (hoverX === null) return null;
    let best: (typeof itemMarks)[number] | null = null;
    for (const m of itemMarks) if (Math.abs(m.x - hoverX) <= 24 && (!best || Math.abs(m.x - hoverX) < Math.abs(best.x - hoverX))) best = m;
    return best;
  });
  const hoverDeath = $derived.by(() => {
    if (hoverX === null) return null;
    return series.deaths.find((d) => Math.abs(x(d.t) - (hoverX as number)) <= 6) ?? null;
  });

  let dragging = false;
  let svgEl: SVGSVGElement | undefined = $state();
  function localX(e: PointerEvent) {
    const r = svgEl!.getBoundingClientRect();
    return e.clientX - r.left;
  }
  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    const target = e.target as Element;
    const mi = target.getAttribute('data-moment');
    if (mi !== null) {
      onpick(Number(mi));
      return;
    }
    const lx = localX(e);
    if (lx < X0 - 4) return;
    dragging = true;
    svgEl?.setPointerCapture(e.pointerId);
    onscrub(tAt(lx));
  }
  function move(e: PointerEvent) {
    const lx = localX(e);
    hoverX = lx >= X0 && lx <= X1 ? lx : null;
    if (dragging) onscrub(tAt(lx));
  }
  function up(e: PointerEvent) {
    dragging = false;
    if (svgEl?.hasPointerCapture(e.pointerId)) svgEl.releasePointerCapture(e.pointerId);
  }

  function key(e: KeyboardEvent) {
    let step = 0;
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') step = e.altKey ? 60 : e.shiftKey ? 10 : 1;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') step = e.altKey ? -60 : e.shiftKey ? -10 : -1;
    else if (e.key === 'PageUp') step = 60;
    else if (e.key === 'PageDown') step = -60;
    if (step !== 0) {
      e.preventDefault();
      onscrub(clamp(t + step, 0, dur));
    } else if (e.key === 'Home') {
      e.preventDefault();
      onscrub(0);
    } else if (e.key === 'End') {
      e.preventDefault();
      onscrub(dur);
    }
  }

  const buybacks = $derived(series.deaths.filter((d) => d.buyback_t !== null).length);
  const sx = $derived(x(t));
  const nwNow = $derived(nwAt(t));
  const lhNow = $derived(lhAt(t));
  const flagW = 50;
  const flagX = $derived(clamp(sx - flagW / 2, X0 - 8, W - flagW - 2));
  const tipLeft = $derived(hoverX === null ? 0 : hoverX > (X0 + X1) / 2 ? hoverX - 196 : hoverX + 12);
</script>

<div class="relative" bind:clientWidth={W}>
  <div
    role="slider"
    tabindex="0"
    aria-label="Match timeline"
    aria-valuemin={0}
    aria-valuemax={dur}
    aria-valuenow={t}
    aria-valuetext={valuetext}
    class="relative rounded-md outline-offset-4 select-none"
    onkeydown={key}
  >
    <svg
      bind:this={svgEl}
      width={W}
      height={HEIGHT}
      viewBox="0 0 {W} {HEIGHT}"
      class="block touch-none"
      role="presentation"
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={up}
      onpointerleave={() => (hoverX = null)}
    >
      <!-- plot hit area -->
      <rect x={X0} y={TOP} width={X1 - X0} height={BOTTOM - TOP} fill="transparent" class="cursor-ew-resize" />

      <!-- selected moment column through all lanes -->
      {#if sel}
        <rect
          x={x(sel.start_t)}
          y={TOP}
          width={Math.max(2, x(sel.end_t) - x(sel.start_t))}
          height={BOTTOM - TOP}
          fill={MOMENT_COLOR[sel.severity]}
          opacity="0.1"
          pointer-events="none"
        />
      {/if}

      <!-- lane rules -->
      {#each [Y.lh, Y.deaths, Y.items, Y.moments, BOTTOM] as yy (yy)}
        <line x1={narrow ? 0 : 16} x2={W} y1={yy} y2={yy} stroke="var(--chart-grid)" />
      {/each}

      <!-- lane labels -->
      <g class="pointer-events-none" font-size="13">
        <text x={narrow ? 4 : 16} y={Y.nw + 18} class="fill-fg font-semibold">Net worth</text>
        <text x={narrow ? 4 : 16} y={Y.nw + 36} class="fill-muted" font-size="12">{narrow ? 'vs band' : 'vs your band'}</text>
        <text x={narrow ? 4 : 16} y={Y.lh + 18} class="fill-fg font-semibold">LH / min</text>
        {#if lhMedian !== null}<text x={narrow ? 4 : 16} y={Y.lh + 36} class="fill-muted" font-size="12">median {dec1(lhMedian)}</text>{/if}
        <text x={narrow ? 4 : 16} y={Y.deaths + 17} class="fill-fg font-semibold">Deaths</text>
        <text x={narrow ? 4 : 16} y={Y.deaths + 33} class="fill-muted" font-size="12"
          >{series.deaths.length}{buybacks ? `, ${plural(buybacks, 'buyback')}` : ''}</text
        >
        <text x={narrow ? 4 : 16} y={Y.items + 20} class="fill-fg font-semibold">Items</text>
        <text x={narrow ? 4 : 16} y={Y.items + 38} class="fill-muted" font-size="12">{plural(series.items.length, 'purchase')}</text>
        <text x={narrow ? 4 : 16} y={Y.moments + 18} class="fill-fg font-semibold">Moments</text>
        <text x={narrow ? 4 : 16} y={Y.moments + 35} class="fill-muted" font-size="12">{moments.length} fired</text>
      </g>

      <!-- 1. net worth -->
      <g pointer-events="none">
        {#each nwAxis.ticks as v (v)}
          <line x1={X0} x2={X1} y1={yNW(v)} y2={yNW(v)} stroke="var(--chart-grid)" />
          <text x={X0 + 4} y={yNW(v) - 4} font-size="11" class="num-mono fill-muted">{kfmt(v)}</text>
        {/each}
        <line x1={X0} x2={X1} y1={yNW(0)} y2={yNW(0)} stroke="var(--chart-grid)" />
        {#if band}
          {#each bandShapes.areas as d, i (i)}<path {d} fill="var(--chart-band)" />{/each}
          <path d={bandShapes.lo} fill="none" stroke="var(--chart-band-line)" stroke-width="1" />
          <path d={bandShapes.hi} fill="none" stroke="var(--chart-band-line)" stroke-width="1" />
          <path d={bandShapes.median} fill="none" stroke="var(--chart-band-line)" stroke-width="1" stroke-dasharray="4 4" />
        {:else}
          <text x={X0 + 12} y={Y.nw + 26} font-size="12" class="fill-muted">
            Benchmark needs {series.benchmark.required} games on this hero. You have {series.benchmark.games}.
          </text>
        {/if}
        <path d={nwPath} fill="none" stroke="var(--chart-1)" stroke-width="2" stroke-linejoin="round" />
      </g>

      <!-- 2. LH/min -->
      <g pointer-events="none">
        {#if lhMedian !== null}
          <line x1={X0} x2={X1} y1={yLH(lhMedian)} y2={yLH(lhMedian)} stroke="var(--chart-axis)" stroke-dasharray="4 4" />
        {/if}
        <path d={lhPath} fill="none" stroke="var(--chart-3)" stroke-width="1.5" stroke-linejoin="round" />
      </g>

      <!-- 3. deaths -->
      <g pointer-events="none">
        {#each series.deaths as d (d.t)}
          {@const dx = x(d.t)}
          <line x1={dx} x2={dx} y1={Y.deaths + 17} y2={Y.deaths + 27} stroke="var(--bad)" stroke-width="2" />
          <circle cx={dx} cy={Y.deaths + 14} r="3.5" fill={d.buyback_t !== null ? 'var(--surface)' : 'var(--bad)'} stroke="var(--bad)" stroke-width="1.5" />
        {/each}
      </g>

      <!-- 4. items -->
      <g pointer-events="none">
        {#each itemMarks as m (m.it.name + m.it.t)}
          <rect
            x={m.x - 4}
            y={Y.items + 14}
            width="8"
            height="8"
            transform="rotate(45 {m.x} {Y.items + 18})"
            fill="var(--chart-2)"
          />
          {#if m.spaced || hoverItem === m}
            <text
              x={clamp(m.x, X0 + 30, X1 - 30)}
              y={Y.items + (m.row === 0 ? 40 : 50)}
              text-anchor="middle"
              font-size="12"
              class={hoverItem === m ? 'fill-fg' : 'fill-muted'}>{m.it.display_name}</text
            >
          {/if}
        {/each}
      </g>

      <!-- 5. moments -->
      <g>
        {#each bars as b (b.i)}
          <rect
            data-moment={b.i}
            x={b.x}
            y={Y.moments + 6 + b.row * 18}
            width={b.w}
            height="14"
            rx="3"
            fill={b.color}
            opacity={selected === null || selected === b.i ? 1 : 0.8}
            stroke={selected === b.i ? 'var(--fg)' : 'none'}
            stroke-width="2"
            class="cursor-pointer"
          />
        {/each}
      </g>

      <!-- time axis -->
      <g pointer-events="none">
        {#each ticks as tt (tt)}
          <line x1={x(tt)} x2={x(tt)} y1={BOTTOM} y2={BOTTOM + 4} stroke="var(--chart-axis)" />
          <text x={x(tt)} y={BOTTOM + 18} text-anchor={x(tt) > X1 - 18 ? 'end' : 'middle'} font-size="11" class="num-mono fill-muted">{clock(tt)}</text>
        {/each}
      </g>

      <!-- scrubber -->
      <g pointer-events="none">
        <line x1={sx} x2={sx} y1={TOP - 6} y2={BOTTOM} stroke="var(--accent)" stroke-width="1" />
        <rect x={flagX} y={2} width={flagW} height={20} rx="4" fill="var(--accent)" />
        <text x={flagX + flagW / 2} y={16} text-anchor="middle" font-size="12" class="num-mono fill-on-accent font-semibold">{clock(t)}</text>
        <circle cx={sx} cy={TOP - 3} r="6" fill="var(--accent)" stroke="var(--surface)" stroke-width="2" />
        {#if nwNow !== null}<circle cx={sx} cy={yNW(nwNow)} r="4" fill="var(--chart-1)" stroke="var(--surface)" stroke-width="1.5" />{/if}
        {#if lhNow !== null}<circle cx={sx} cy={yLH(lhNow)} r="3.5" fill="var(--chart-3)" stroke="var(--surface)" stroke-width="1.5" />{/if}
      </g>

      {#if hoverX !== null}
        <line x1={hoverX} x2={hoverX} y1={TOP} y2={BOTTOM} stroke="var(--chart-axis)" stroke-dasharray="2 3" pointer-events="none" />
      {/if}
    </svg>
  </div>

  {#if hoverX !== null && hoverT !== null}
    <div
      class="pointer-events-none absolute z-10 w-[184px] rounded-md border border-line bg-surface-3 px-3 py-2 text-xs shadow-2"
      style="left:{tipLeft}px; top:{TOP + 8}px"
      aria-hidden="true"
    >
      <div class="num-mono mb-1 font-semibold text-fg">{clock(hoverT)}</div>
      <div class="flex justify-between gap-2 text-muted">Net worth <span class="num text-fg">{int(nwAt(hoverT))}</span></div>
      <div class="flex justify-between gap-2 text-muted">LH/min <span class="num text-fg">{dec1(lhAt(hoverT))}</span></div>
      {#if hoverDeath}
        <div class="mt-1 text-bad">
          Died at {clock(hoverDeath.t)}, <span class="num">{int(hoverDeath.gold_lost)}</span> gold lost{hoverDeath.buyback_t !== null ? ', bought back' : ''}
        </div>
      {/if}
      {#if hoverItem}
        <div class="mt-1 text-fg">{hoverItem.it.display_name} <span class="num text-muted">{clock(hoverItem.it.t)}</span></div>
      {/if}
    </div>
  {/if}

  <!-- legend -->
  <ul class="mt-3 flex flex-wrap gap-x-5 gap-y-1.5 px-4 text-sm text-muted" aria-label="Legend">
    <li class="flex items-center gap-2"><span class="h-2.5 w-4 rounded-sm bg-chart-1" aria-hidden="true"></span>Net worth</li>
    {#if band}
      <li class="flex items-center gap-2">
        <span class="h-2.5 w-4 rounded-sm border border-line-strong bg-chart-band" aria-hidden="true"></span>Your band on this hero ({plural(
          series.benchmark.games,
          'game',
        )})
      </li>
    {/if}
    <li class="flex items-center gap-2"><span class="h-2.5 w-4 rounded-sm bg-chart-3" aria-hidden="true"></span>LH/min</li>
    <li class="flex items-center gap-2"><span class="h-2.5 w-4 rounded-sm bg-warn" aria-hidden="true"></span>Waste</li>
    <li class="flex items-center gap-2"><span class="h-2.5 w-4 rounded-sm bg-bad" aria-hidden="true"></span>Death</li>
    <li class="flex items-center gap-2"><span class="h-2.5 w-4 rounded-sm bg-info" aria-hidden="true"></span>Timing</li>
  </ul>
</div>
