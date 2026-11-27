<script lang="ts" module>
  export interface MapPin {
    placeId: number;
    day: number;
    index: number;
    name: string;
    kind: string;
    x: number;
    y: number;
    arrive: number | null;
  }
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import type { Evaluation, MapData, PlaceBrief } from '../api/types';
  import { clock } from '../format';
  import { dayBg, dayFill, dayStroke, kindFill } from '../visual';
  import Skeleton from '../components/Skeleton.svelte';
  import ErrorState from '../components/ErrorState.svelte';

  // SVG map in the API's local metres (x east, y south = SVG order). Places carry x_m/y_m; legs come from
  // the evaluation response. Zoom/pan state is the viewBox.
  let {
    map,
    error = null,
    onretry,
    pins,
    evaluation,
    stay,
    days,
    selectedDay,
    selectedPlaceId,
    allDays = false,
    dimmed = false,
    onselect,
    focusRequest = 0,
  }: {
    map: MapData | null;
    error?: string | null;
    onretry?: () => void;
    pins: MapPin[];
    evaluation: Evaluation | null;
    stay: PlaceBrief | null;
    days: number;
    selectedDay: number;
    selectedPlaceId: number | null;
    allDays?: boolean;
    dimmed?: boolean;
    onselect: (placeId: number) => void;
    /** Increment to centre the map on the selected stop. */
    focusRequest?: number;
  } = $props();

  type VB = { x: number; y: number; w: number; h: number };
  let box: HTMLDivElement | null = $state(null);
  let cw = $state(800);
  let ch = $state(500);
  let vb = $state<VB | null>(null);
  let hover = $state<number | null>(null);

  const extent = $derived.by<VB | null>(() => {
    if (!map) return null;
    const px = map.width_m * 0.04;
    const py = map.height_m * 0.04;
    return { x: -px, y: -py, w: map.width_m + 2 * px, h: map.height_m + 2 * py };
  });
  $effect(() => {
    if (extent && !vb) vb = { ...extent };
  });
  // first time stops are known, frame them (slice would otherwise crop a wide stage arbitrarily)
  let fitted = false;
  $effect(() => {
    if (!fitted && extent && pins.length > 0 && box) {
      fitted = true;
      untrack(fit);
    }
  });
  const view = $derived(vb ?? extent ?? { x: 0, y: 0, w: 1000, h: 1000 });
  /** metres per screen pixel (slice = the larger scale wins) */
  const k = $derived(Math.min(view.w / Math.max(cw, 1), view.h / Math.max(ch, 1)));

  $effect(() => {
    if (!box) return;
    const ro = new ResizeObserver(([e]) => {
      if (!e) return;
      cw = e.contentRect.width;
      ch = e.contentRect.height;
    });
    ro.observe(box);
    return () => ro.disconnect();
  });

  function clampVB(v: VB): VB {
    if (!extent) return v;
    const minW = extent.w / 6;
    const w = Math.max(minW, Math.min(extent.w, v.w));
    const h = (v.h / v.w) * w;
    const mx = extent.w * 0.1;
    const my = extent.h * 0.1;
    const x = Math.max(extent.x - mx, Math.min(extent.x + extent.w + mx - w, v.x));
    const y = Math.max(extent.y - my, Math.min(extent.y + extent.h + my - h, v.y));
    return { x, y, w, h };
  }
  function zoomAt(f: number, cx = view.x + view.w / 2, cy = view.y + view.h / 2) {
    const w = view.w / f;
    const h = view.h / f;
    vb = clampVB({ x: cx - (cx - view.x) / f, y: cy - (cy - view.y) / f, w, h });
  }
  function pan(dx: number, dy: number) {
    vb = clampVB({ ...view, x: view.x + dx, y: view.y + dy });
  }
  function fit() {
    if (!extent) return;
    const pts = pins.map((p) => [p.x, p.y] as const);
    if (stay) pts.push([stay.x_m, stay.y_m]);
    if (pts.length < 2) {
      vb = { ...extent };
      return;
    }
    const xs = pts.map((p) => p[0]);
    const ys = pts.map((p) => p[1]);
    const pad = 600;
    const x0 = Math.min(...xs) - pad;
    const y0 = Math.min(...ys) - pad;
    const w0 = Math.max(...xs) - x0 + pad;
    const h0 = Math.max(...ys) - y0 + pad;
    // keep the box aspect so "slice" does not crop the stops
    const r = box?.getBoundingClientRect();
    const ar = r && r.width > 0 ? r.height / r.width : ch / Math.max(cw, 1);
    const w = Math.max(w0, h0 / ar);
    const h = w * ar;
    vb = clampVB({ x: x0 - (w - w0) / 2, y: y0 - (h - h0) / 2, w, h });
  }
  function centreOn(x: number, y: number) {
    vb = clampVB({ ...view, x: x - view.w / 2, y: y - view.h / 2 });
  }
  let lastFocus = 0;
  $effect(() => {
    if (focusRequest !== lastFocus) {
      lastFocus = focusRequest;
      const p = pins.find((q) => q.placeId === selectedPlaceId);
      if (p) centreOn(p.x, p.y);
    }
  });

  function toMap(e: { clientX: number; clientY: number }): [number, number] {
    const r = box!.getBoundingClientRect();
    // slice: content centred, scale 1/k px per metre
    const ox = view.x + view.w / 2 + (e.clientX - r.left - r.width / 2) * k;
    const oy = view.y + view.h / 2 + (e.clientY - r.top - r.height / 2) * k;
    return [ox, oy];
  }
  function onwheel(e: WheelEvent) {
    e.preventDefault();
    const [mx, my] = toMap(e);
    zoomAt(e.deltaY < 0 ? 1.2 : 1 / 1.2, mx, my);
  }
  let drag: { id: number; x: number; y: number; vx: number; vy: number } | null = null;
  const touches = new Map<number, { x: number; y: number }>();
  let pinchD = 0;
  function onpointerdown(e: PointerEvent) {
    if ((e.target as Element).closest('[data-pin],[data-maptool]')) return;
    touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (touches.size === 2) {
      const [a, b] = [...touches.values()] as [{ x: number; y: number }, { x: number; y: number }];
      pinchD = Math.hypot(a.x - b.x, a.y - b.y);
      drag = null;
      return;
    }
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, vx: view.x, vy: view.y };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  }
  function onpointermove(e: PointerEvent) {
    if (touches.has(e.pointerId)) touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (touches.size === 2 && pinchD > 0) {
      const [a, b] = [...touches.values()] as [{ x: number; y: number }, { x: number; y: number }];
      const d = Math.hypot(a.x - b.x, a.y - b.y);
      const [mx, my] = toMap({ clientX: (a.x + b.x) / 2, clientY: (a.y + b.y) / 2 });
      zoomAt(d / pinchD, mx, my);
      pinchD = d;
      return;
    }
    if (!drag || drag.id !== e.pointerId) return;
    vb = clampVB({ ...view, x: drag.vx - (e.clientX - drag.x) * k, y: drag.vy - (e.clientY - drag.y) * k });
  }
  function onpointerup(e: PointerEvent) {
    touches.delete(e.pointerId);
    if (touches.size < 2) pinchD = 0;
    if (drag?.id === e.pointerId) drag = null;
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.target !== box) return;
    const step = view.w * 0.1;
    const keys: Record<string, () => void> = {
      ArrowLeft: () => pan(-step, 0),
      ArrowRight: () => pan(step, 0),
      ArrowUp: () => pan(0, -step),
      ArrowDown: () => pan(0, step),
      '+': () => zoomAt(1.4),
      '=': () => zoomAt(1.4),
      '-': () => zoomAt(1 / 1.4),
      '0': () => fit(),
    };
    const f = keys[e.key];
    if (f && !e.metaKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      e.stopPropagation();
      f();
    }
  }

  const ring = (r: [number, number][]) => (r.length ? `M${r.map((p) => `${p[0]} ${p[1]}`).join('L')}Z` : '');
  const line = (r: [number, number][]) => r.map((p) => `${p[0]},${p[1]}`).join(' ');
  const districtFill = ['fill-map-district-a', 'fill-map-district-b', 'fill-map-district-c', 'fill-map-district-d'];

  function at(id: number | null): [number, number] | null {
    if (id == null) return stay ? [stay.x_m, stay.y_m] : null;
    const p = pins.find((q) => q.placeId === id);
    if (p) return [p.x, p.y];
    for (const d of evaluation?.days ?? []) for (const s of d.stops) if (s.place.id === id) return [s.place.x_m, s.place.y_m];
    return null;
  }
  const legs = $derived(
    (evaluation?.days ?? []).flatMap((d) =>
      d.legs.flatMap((l, i) => {
        const a = at(l.from_place_id);
        const b = at(l.to_place_id);
        return a && b ? [{ key: `${d.day_index}-${i}`, day: d.day_index, a, b, minutes: l.minutes, id: l.to_place_id ?? -1 }] : [];
      }),
    ),
  );
  const strong = (d: number) => allDays || d === selectedDay;
  const tabOrder = $derived([...pins].sort((a, b) => a.day - b.day || a.index - b.index));
  const selectedPin = $derived(pins.find((p) => p.placeId === selectedPlaceId) ?? null);

  const scale = $derived.by(() => {
    const target = cw * k * 0.18;
    const nice = [100, 200, 250, 500, 1000, 2000, 2500, 5000];
    const m = nice.reduce((best, n) => (Math.abs(n - target) < Math.abs(best - target) ? n : best), 1000);
    return { m, px: m / k, label: m >= 1000 ? `${m / 1000} km` : `${m} m` };
  });
</script>

<div class="relative h-full min-h-0 overflow-hidden bg-map-water">
  {#if error && !map}
    <div class="grid h-full place-items-center p-6">
      <div class="w-full max-w-md">
        <ErrorState message="The map could not load. Check your connection and retry." {onretry} />
      </div>
    </div>
  {:else if !map}
    <div class="h-full bg-map-land p-6" aria-busy="true" aria-label="Loading map">
      <Skeleton height={14} width="30%" />
    </div>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      bind:this={box}
      class="h-full w-full touch-none select-none outline-offset-[-3px] {dimmed ? 'opacity-60' : ''}"
      role="application"
      aria-label="Map of {map.city}"
      tabindex="0"
      {onkeydown}
      {onwheel}
      {onpointerdown}
      {onpointermove}
      {onpointerup}
      onpointercancel={onpointerup}
    >
      <svg viewBox="{view.x} {view.y} {view.w} {view.h}" preserveAspectRatio="xMidYMid slice" class="block h-full w-full" aria-hidden="false">
        <g aria-hidden="true">
          <rect x={view.x - view.w} y={view.y - view.h} width={view.w * 3} height={view.h * 3} class="fill-map-water" />
          <path d={ring(map.coast)} class="fill-map-land stroke-map-water-line" stroke-width={6 * k} stroke-linejoin="round" />
          {#each map.districts as d, i (d.id)}
            <path d={ring(d.polygon)} class="{districtFill[i % 4]} stroke-map-district-line" stroke-width={1.5 * k} />
          {/each}
          {#each map.parks as p (p.id)}
            <path d={ring(p.polygon)} class="fill-map-park" />
          {/each}
          {#each map.roads as r (r.id)}
            <polyline points={line(r.line)} fill="none" stroke-linecap="round" stroke-linejoin="round" class={r.class === 'main' ? 'stroke-map-road-major-casing' : 'stroke-map-road-casing'} stroke-width={(r.class === 'main' ? 8 : 5) * k} />
          {/each}
          {#each map.roads as r (r.id)}
            <polyline points={line(r.line)} fill="none" stroke-linecap="round" stroke-linejoin="round" class={r.class === 'main' ? 'stroke-map-road-major' : 'stroke-map-road'} stroke-width={(r.class === 'main' ? 6 : 3.5) * k} />
          {/each}
          {#each map.districts as d (d.id)}
            <text x={d.label[0]} y={d.label[1]} text-anchor="middle" class="fill-map-label font-sans font-semibold uppercase" font-size={11 * k} letter-spacing={2 * k}>{d.name}</text>
          {/each}
          <text x={map.water_label[0]} y={map.water_label[1]} text-anchor="middle" class="fill-map-label-water font-serif italic" font-size={16 * k}>Calloway Sound</text>

          {#each legs.filter((l) => !strong(l.day)) as l (l.key)}
            <line x1={l.a[0]} y1={l.a[1]} x2={l.b[0]} y2={l.b[1]} class={dayStroke(l.day)} stroke-width={3.5 * k} stroke-linecap="round" opacity="0.38" />
          {/each}
          {#each legs.filter((l) => strong(l.day)) as l (l.key)}
            {@const mx = (l.a[0] + l.b[0]) / 2}
            {@const my = (l.a[1] + l.b[1]) / 2}
            {@const ang = (Math.atan2(l.b[1] - l.a[1], l.b[0] - l.a[0]) * 180) / Math.PI}
            <g data-leg data-day={l.day}>
              <line x1={l.a[0]} y1={l.a[1]} x2={l.b[0]} y2={l.b[1]} class={dayStroke(l.day)} stroke-width={5 * k} stroke-linecap="round" />
              <path d="M-5 -4 L5 0 L-5 4z" transform="translate({l.a[0] + (l.b[0] - l.a[0]) * 0.7} {l.a[1] + (l.b[1] - l.a[1]) * 0.7}) rotate({ang}) scale({k})" class="{dayFill(l.day)} stroke-surface" stroke-width="1.5" />
              <circle cx={mx} cy={my} r={7 * k} class="{dayFill(l.day)} stroke-surface" stroke-width={1.5 * k} />
              <text x={mx} y={my} dy={4 * k} text-anchor="middle" class="fill-ink-inverse font-sans font-bold" font-size={9 * k}>{l.day + 1}</text>
              {#if hover === l.id}
                <text x={mx} y={my - 12 * k} text-anchor="middle" class="fill-ink font-mono font-semibold" font-size={11 * k}>{l.minutes} min</text>
              {/if}
            </g>
          {/each}
        </g>

        {#if stay}
          <rect x={stay.x_m - 10 * k} y={stay.y_m - 10 * k} width={20 * k} height={20 * k} rx={4 * k} class="fill-kind-stay stroke-surface" stroke-width={2 * k} aria-hidden="true">
            <title>{stay.name}</title>
          </rect>
          <path d="M-5 1 0 -4 5 1V5H-5z" transform="translate({stay.x_m} {stay.y_m}) scale({k})" fill="none" class="stroke-ink-inverse" stroke-width="1.5" aria-hidden="true" />
        {/if}

        {#each tabOrder as p (p.placeId)}
          {@const big = strong(p.day)}
          {@const r = (big ? 13 : 9) * k}
          <g
            data-pin
            role="button"
            tabindex={0}
            aria-label="Day {p.day + 1}, stop {p.index + 1}: {p.name}{p.arrive != null ? `, arrive ${clock(p.arrive)}` : ''}"
            aria-pressed={p.placeId === selectedPlaceId}
            class="cursor-pointer outline-none focus-visible:[&>circle:first-child]:stroke-focus"
            opacity={big ? 1 : 0.6}
            onclick={() => onselect(p.placeId)}
            onkeydown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                onselect(p.placeId);
              }
            }}
            onpointerenter={() => (hover = p.placeId)}
            onpointerleave={() => (hover = null)}
            onfocus={() => (hover = p.placeId)}
            onblur={() => (hover = null)}
          >
            <title>{p.name}</title>
            <circle cx={p.x} cy={p.y} r={r} class="{kindFill[p.kind as keyof typeof kindFill] ?? 'fill-kind-sight'} stroke-surface" stroke-width={2 * k} />
            {#if big}
              <text x={p.x} y={p.y} dy={4 * k} text-anchor="middle" class="pointer-events-none fill-ink-inverse font-sans font-bold" font-size={12 * k}>{p.index + 1}</text>
            {/if}
          </g>
        {/each}

        {#if selectedPin}
          {@const w = (selectedPin.name.length * 7 + 16) * k}
          <g aria-hidden="true" class="pointer-events-none">
            <circle cx={selectedPin.x} cy={selectedPin.y} r={28 * k} class="fill-ghost" />
            <circle cx={selectedPin.x} cy={selectedPin.y} r={21 * k} fill="none" class="stroke-accent" stroke-width={3 * k} />
            <rect x={selectedPin.x - w / 2} y={selectedPin.y - 54 * k} width={w} height={22 * k} rx={4 * k} class="fill-surface stroke-line-strong" stroke-width={k} />
            <text x={selectedPin.x} y={selectedPin.y - 39 * k} text-anchor="middle" class="fill-ink font-sans font-semibold" font-size={12 * k}>{selectedPin.name}</text>
          </g>
        {/if}
      </svg>
    </div>

    <div class="absolute right-3 top-3 grid gap-1" data-maptool>
      {#each [{ l: 'Zoom in', t: '+', f: () => zoomAt(1.4) }, { l: 'Zoom out', t: '−', f: () => zoomAt(1 / 1.4) }, { l: 'Fit all stops', t: 'Fit', f: fit }] as b (b.l)}
        <button type="button" aria-label={b.l} title={b.l} onclick={b.f} class="grid h-8 min-w-8 place-items-center rounded-md border border-line-strong bg-surface px-1 text-sm font-semibold shadow-[var(--shadow-1)] hover:bg-surface-2">{b.t}</button>
      {/each}
    </div>

    <div class="absolute bottom-3 left-3 flex items-center gap-3 rounded-md border border-line bg-surface px-2.5 py-1.5 text-xs shadow-[var(--shadow-1)]" data-maptool>
      {#each Array.from({ length: days }, (_, d) => d) as d (d)}
        <span class="flex items-center gap-1.5"><i class="inline-block h-1 w-4.5 rounded-xs {dayBg(d)}"></i>Day {d + 1}</span>
      {/each}
      <span class="flex items-center gap-1.5 border-l border-line pl-3">
        <i class="inline-block h-1.5 border-x border-b border-ink" style="width: {scale.px}px" aria-hidden="true"></i>
        <span class="num">{scale.label}</span>
      </span>
    </div>
  {/if}
</div>
