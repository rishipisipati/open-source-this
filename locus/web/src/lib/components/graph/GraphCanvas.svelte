<script lang="ts">
  import { onMount, tick, type Snippet } from 'svelte';
  import type { Poi, Viewport } from '../../api/types';
  import type { Layer } from '../../graph/engine';
  import { KIND_LABEL } from '../../graph/engine';
  import { canvasTheme, readColors, type CanvasColors } from '../../graph/palette.svelte';
  import { Projection, fit, gridStep, pan, resize, tickLabel, zoomAt, type Size } from '../../graph/view';
  import { fmt, coord } from '../../graph/num';
  import { toasts } from '../../stores/toast.svelte';
  import PoiPopover from './PoiPopover.svelte';

  // The shared graph canvas (Workspace, History overlay, Shared view, Embed).
  // It only RENDERS what /api/evaluate returned (world-coordinate polylines, points, fills, POIs)
  // plus grid/axes/labels. Pan and zoom re-project the last geometry immediately; `onsettle`
  // fires when the view comes to rest so the owner can refetch at the new viewport.
  let {
    layers,
    ghosts = [],
    home,
    view = $bindable(null),
    onsettle,
    refetching = false,
    elapsedMs = null,
    truncated = false,
    description = '',
    activeId = null,
    label = 'Graph canvas',
    chips = true,
    showDescription = true,
    descriptionOpen = $bindable(false),
    descriptionKey = null,
    grid = true,
    axisLabels = true,
    compact = false,
    banner,
    center,
    corner,
    bottomLeft,
    legend,
  }: {
    layers: Layer[];
    ghosts?: Layer[];
    home: Viewport;
    view?: Viewport | null;
    onsettle?: (view: Viewport, size: Size) => void;
    refetching?: boolean;
    elapsedMs?: number | null;
    truncated?: boolean;
    description?: string;
    activeId?: string | null;
    label?: string;
    chips?: boolean;
    showDescription?: boolean;
    descriptionOpen?: boolean;
    /** Shortcut that toggles the card, shown in the collapsed pill (e.g. "Alt+D"). */
    descriptionKey?: string | null;
    grid?: boolean;
    axisLabels?: boolean;
    compact?: boolean;
    banner?: Snippet;
    center?: Snippet;
    corner?: Snippet;
    bottomLeft?: Snippet;
    /** Replaces the range chips top-left (History overlay legend). */
    legend?: Snippet;
  } = $props();

  const uid = $props.id();
  let wrap: HTMLDivElement | null = $state(null);
  let canvas: HTMLCanvasElement | null = $state(null);
  let surface: HTMLDivElement | null = $state(null);
  let size = $state<Size>({ w: 0, h: 0 });
  let dpr = $state(1);

  // ------------------------------------------------------------------ view + settle
  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  function settleSoon(ms = 140) {
    clearTimeout(settleTimer);
    settleTimer = setTimeout(() => {
      if (view && size.w > 0) onsettle?.(view, size);
    }, ms);
  }

  export function reset() {
    if (size.w <= 0) return;
    view = fit(home, size);
    settleSoon(0);
  }
  export function zoomBy(f: number) {
    if (!view || size.w <= 0) return;
    view = zoomAt(view, f, size.w / 2, size.h / 2, size);
    settleSoon();
  }
  export function panBy(dx: number, dy: number) {
    if (!view || size.w <= 0) return;
    view = pan(view, dx, dy, size);
    settleSoon();
  }
  export function focus() {
    surface?.focus();
  }

  // A new home (graph loaded, restored, or "Set current view as home") re-fits the view.
  let homeKey = '';
  $effect(() => {
    const k = JSON.stringify(home);
    if (k === homeKey) return;
    const first = homeKey === '';
    homeKey = k;
    if (!first && size.w > 0) {
      view = fit(home, size);
      settleSoon(0);
    }
  });

  onMount(() => {
    if (!wrap) return;
    const ro = new ResizeObserver(([entry]) => {
      if (!entry) return;
      const next = { w: Math.round(entry.contentRect.width), h: Math.round(entry.contentRect.height) };
      if (next.w <= 0 || next.h <= 0) return;
      const prev = size;
      size = next;
      dpr = window.devicePixelRatio || 1;
      if (!view) {
        view = fit(home, next);
        settleSoon(0);
      } else if (prev.w > 0 && (prev.w !== next.w || prev.h !== next.h)) {
        view = resize(view, prev, next);
        settleSoon(200);
      } else if (prev.w === 0) {
        settleSoon(0);
      }
    });
    ro.observe(wrap);
    // wheel must be non-passive to stop the page from scrolling
    const onwheel = (e: WheelEvent) => {
      if (!view || !canvas) return;
      e.preventDefault();
      const r = canvas.getBoundingClientRect();
      const k = e.ctrlKey ? 0.01 : 0.0015;
      const dy = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
      view = zoomAt(view, Math.exp(-dy * k), e.clientX - r.left, e.clientY - r.top, size);
      settleSoon();
    };
    wrap.addEventListener('wheel', onwheel, { passive: false });
    return () => {
      ro.disconnect();
      wrap?.removeEventListener('wheel', onwheel);
      clearTimeout(settleTimer);
    };
  });

  // ------------------------------------------------------------------ pointer: pan, pinch, hover trace
  const pointers = new Map<number, { x: number; y: number }>();
  let dragging = $state(false);
  let moved = 0;

  function local(e: PointerEvent | MouseEvent) {
    const r = canvas?.getBoundingClientRect();
    return { x: e.clientX - (r?.left ?? 0), y: e.clientY - (r?.top ?? 0) };
  }
  function onpointerdown(e: PointerEvent) {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    surface?.setPointerCapture(e.pointerId);
    pointers.set(e.pointerId, local(e));
    dragging = true;
    moved = 0;
    openPoi = null;
  }
  function onpointermove(e: PointerEvent) {
    const p = local(e);
    if (!pointers.has(e.pointerId)) {
      if (e.pointerType === 'mouse') hoverTrace(p.x, p.y);
      return;
    }
    if (!view) return;
    const prev = pointers.get(e.pointerId)!;
    if (pointers.size === 1) {
      moved += Math.abs(p.x - prev.x) + Math.abs(p.y - prev.y);
      view = pan(view, p.x - prev.x, p.y - prev.y, size);
      trace = null;
    } else if (pointers.size === 2) {
      const other = [...pointers.entries()].find(([id]) => id !== e.pointerId)?.[1];
      if (other) {
        const d0 = Math.hypot(prev.x - other.x, prev.y - other.y);
        const d1 = Math.hypot(p.x - other.x, p.y - other.y);
        if (d0 > 0) view = zoomAt(view, d1 / d0, (p.x + other.x) / 2, (p.y + other.y) / 2, size);
        moved += 10;
      }
    }
    pointers.set(e.pointerId, p);
  }
  function onpointerup(e: PointerEvent) {
    pointers.delete(e.pointerId);
    if (pointers.size === 0) {
      dragging = false;
      if (moved > 2) settleSoon();
    }
  }

  // ------------------------------------------------------------------ trace (view math on returned polylines)
  type Trace = { id: string; x: number; y: number | null; kbd: boolean };
  let trace = $state<Trace | null>(null);
  const traceable = $derived(layers.filter((l) => !l.hidden && l.result.polylines.length > 0));

  function hoverTrace(px: number, py: number) {
    if (!view || trace?.kbd) return;
    const pr = new Projection(view, size);
    let best: Trace | null = null;
    let bestD = 18 * 18;
    for (const l of traceable) {
      for (const pl of l.result.polylines) {
        for (let i = 0; i + 3 < pl.length; i += 2) {
          const ax = pr.sx(pl[i]!);
          const ay = pr.sy(pl[i + 1]!);
          const bx = pr.sx(pl[i + 2]!);
          const by = pr.sy(pl[i + 3]!);
          const dx = bx - ax;
          const dy = by - ay;
          const len = dx * dx + dy * dy;
          const t = len > 0 ? Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / len)) : 0;
          const cx = ax + t * dx;
          const cy = ay + t * dy;
          const d = (px - cx) ** 2 + (py - cy) ** 2;
          if (d < bestD) {
            bestD = d;
            best = { id: l.id, x: pr.wx(cx), y: pr.wy(cy), kbd: false };
          }
        }
      }
    }
    trace = best;
  }

  /** y on a layer's polylines at world x (linear interpolation between returned samples). */
  function yAt(l: Layer, x: number, near: number | null): number | null {
    let best: number | null = null;
    for (const pl of l.result.polylines) {
      for (let i = 0; i + 3 < pl.length; i += 2) {
        const x0 = pl[i]!;
        const x1 = pl[i + 2]!;
        if ((x0 <= x && x <= x1) || (x1 <= x && x <= x0)) {
          const t = x1 === x0 ? 0 : (x - x0) / (x1 - x0);
          const y = pl[i + 1]! + t * (pl[i + 3]! - pl[i + 1]!);
          if (best == null || (near != null && Math.abs(y - near) < Math.abs(best - near))) best = y;
          if (near == null) return best;
        }
      }
    }
    return best;
  }

  function startKeyboardTrace() {
    if (!view || traceable.length === 0) return;
    const l = traceable.find((t) => t.id === activeId) ?? traceable[0]!;
    const x = (view.xmin + view.xmax) / 2;
    trace = { id: l.id, x, y: yAt(l, x, null), kbd: true };
  }
  function moveTrace(dxPx: number) {
    if (!trace || !view) return;
    const l = traceable.find((t) => t.id === trace!.id);
    if (!l) return;
    const x = trace.x + dxPx * ((view.xmax - view.xmin) / size.w);
    trace = { ...trace, x, y: yAt(l, x, trace.y), kbd: true };
    // keep the traced point in view
    const pr = new Projection(view, size);
    const sx = pr.sx(x);
    if (sx < 20 || sx > size.w - 20) {
      view = pan(view, sx < 20 ? 20 - sx : size.w - 20 - sx, 0, size);
      settleSoon();
    }
  }
  function switchTrace(dir: number) {
    if (!trace || traceable.length === 0) return;
    const i = traceable.findIndex((t) => t.id === trace!.id);
    const l = traceable[(i + dir + traceable.length) % traceable.length]!;
    trace = { id: l.id, x: trace.x, y: yAt(l, trace.x, trace.y), kbd: true };
  }

  const traceLayer = $derived(trace ? layers.find((l) => l.id === trace!.id) : undefined);

  // ------------------------------------------------------------------ keyboard
  function onkeydown(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const big = e.shiftKey ? 200 : 40;
    const k = e.key;
    let handled = true;
    if (trace?.kbd && (k === 'ArrowLeft' || k === 'ArrowRight')) moveTrace((k === 'ArrowLeft' ? -1 : 1) * (e.shiftKey ? 10 : 1));
    else if (trace?.kbd && (k === 'ArrowUp' || k === 'ArrowDown')) switchTrace(k === 'ArrowUp' ? -1 : 1);
    else if (k === 'ArrowLeft') panBy(big, 0);
    else if (k === 'ArrowRight') panBy(-big, 0);
    else if (k === 'ArrowUp') panBy(0, big);
    else if (k === 'ArrowDown') panBy(0, -big);
    else if (k === '+' || k === '=') zoomBy(1.25);
    else if (k === '-' || k === '_') zoomBy(0.8);
    else if (k === '0' || k === 'Home') reset();
    else if (k === 't' || k === 'T') {
      if (trace?.kbd) trace = null;
      else startKeyboardTrace();
    } else if (k === 'Escape' && trace) trace = null;
    else handled = false;
    if (handled) e.preventDefault();
  }

  // ------------------------------------------------------------------ POIs
  type PoiItem = { key: string; layer: Layer; poi: Poi; sx: number; sy: number; label: string };
  let hoverPoi = $state<string | null>(null);
  let openPoi = $state<string | null>(null);
  let labels = $state<string[]>([]);

  const textOf = (id: string | undefined) => (id ? layers.find((l) => l.id === id)?.text : undefined);
  const poiItems = $derived.by((): PoiItem[] => {
    if (!view || size.w <= 0) return [];
    const pr = new Projection(view, size);
    const out: PoiItem[] = [];
    const seen = new Set<string>();
    for (const l of layers) {
      if (l.hidden) continue;
      for (const poi of l.result.pois) {
        const sx = pr.sx(poi.x);
        const sy = pr.sy(poi.y);
        if (sx < -4 || sy < -4 || sx > size.w + 4 || sy > size.h + 4) continue;
        const key = `${l.id}:${poi.kind}:${poi.x.toFixed(6)}:${poi.y.toFixed(6)}`;
        // an intersection is reported on both rows; show one dot
        const dedupe = poi.kind === 'intersection' ? `i:${poi.x.toFixed(6)}:${poi.y.toFixed(6)}` : key;
        if (seen.has(dedupe)) continue;
        seen.add(dedupe);
        const kind = KIND_LABEL[poi.kind] ?? 'Point';
        const label =
          poi.kind === 'intersection'
            ? `${kind} of ${l.text} and ${textOf(poi.with_id) ?? 'another curve'} at ${coord(poi.x, poi.y)}`
            : `${kind} of ${l.text} at ${coord(poi.x, poi.y)}`;
        out.push({ key, layer: l, poi, sx, sy, label });
        if (out.length >= 200) break;
      }
    }
    return out.sort((a, b) => a.poi.x - b.poi.x);
  });
  const openItem = $derived(openPoi ? poiItems.find((p) => p.key === openPoi) : undefined);

  function toggleLabel(key: string) {
    labels = labels.includes(key) ? labels.filter((k) => k !== key) : [...labels, key];
  }
  async function closePoi(refocus = true) {
    const k = openPoi;
    openPoi = null;
    if (refocus && k) {
      await tick();
      wrap?.querySelector<HTMLButtonElement>(`button[data-poi="${CSS.escape(k)}"]`)?.focus();
    }
  }
  async function copyPoi(p: PoiItem) {
    const text = p.poi.kind === 'y_intercept' ? fmt(p.poi.y, 6) : p.poi.kind.startsWith('extremum') ? coord(p.poi.x, p.poi.y, 6) : fmt(p.poi.x, 6);
    try {
      await navigator.clipboard.writeText(text);
      toasts.success(`Copied ${text}`);
    } catch {
      toasts.info(`Value: ${text}`);
    }
  }

  // ------------------------------------------------------------------ live description (polite, <= 1 per 2 s)
  let announced = $state('');
  let lastAnnounce = 0;
  let announceTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const d = description;
    clearTimeout(announceTimer);
    const wait = Math.max(0, 2000 - (Date.now() - lastAnnounce));
    announceTimer = setTimeout(() => {
      announced = d;
      lastAnnounce = Date.now();
    }, wait);
    return () => clearTimeout(announceTimer);
  });

  // ------------------------------------------------------------------ drawing
  const colors = $derived.by((): CanvasColors | null => {
    void canvasTheme.tick;
    return typeof document === 'undefined' ? null : readColors();
  });
  const MONO = '"Spline Sans Mono Variable", "Spline Sans Mono", ui-monospace, monospace';

  let frame = 0;
  $effect(() => {
    // dependencies
    void [layers, ghosts, view, size.w, size.h, dpr, colors, activeId, hoverPoi, openPoi, labels.length, trace, grid, axisLabels];
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  });

  function crisp(v: number, lwd: number): number {
    return (Math.round(v * dpr) + (lwd % 2 ? 0.5 : 0)) / dpr;
  }
  const clampPx = (v: number) => Math.max(-1e6, Math.min(1e6, v));

  function strokeFlat(ctx: CanvasRenderingContext2D, pr: Projection, pl: number[]) {
    if (pl.length < 2) return;
    ctx.moveTo(clampPx(pr.sx(pl[0]!)), clampPx(pr.sy(pl[1]!)));
    for (let i = 2; i + 1 < pl.length; i += 2) ctx.lineTo(clampPx(pr.sx(pl[i]!)), clampPx(pr.sy(pl[i + 1]!)));
  }

  function dash(style: string, w: number): number[] {
    if (style === 'dashed') return [w * 3.2, w * 2.4];
    if (style === 'dotted') return [0.1, w * 2.2];
    return [];
  }

  function draw() {
    const c = canvas;
    const col = colors;
    if (!c || !col || !view || size.w <= 0) return;
    const W = Math.round(size.w * dpr);
    const H = Math.round(size.h * dpr);
    if (c.width !== W || c.height !== H) {
      c.width = W;
      c.height = H;
    }
    const ctx = c.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalAlpha = 1;
    ctx.fillStyle = col.canvas;
    ctx.fillRect(0, 0, size.w, size.h);
    const pr = new Projection(view, size);
    const upp = (view.xmax - view.xmin) / size.w;
    const step = gridStep(upp);
    const ystep = gridStep((view.ymax - view.ymin) / size.h);

    // grid
    const lw1 = Math.max(1, Math.round(dpr));
    ctx.lineWidth = lw1 / dpr;
    if (grid) {
      for (const [s, color] of [
        [step / 2, col.gridMinor],
        [step, col.gridMajor],
      ] as const) {
        const sy = s === step ? ystep : ystep / 2;
        ctx.strokeStyle = color;
        ctx.beginPath();
        for (let x = Math.ceil(view.xmin / s) * s; x <= view.xmax; x += s) {
          const px = crisp(pr.sx(x), lw1);
          ctx.moveTo(px, 0);
          ctx.lineTo(px, size.h);
        }
        for (let y = Math.ceil(view.ymin / sy) * sy; y <= view.ymax; y += sy) {
          const py = crisp(pr.sy(y), lw1);
          ctx.moveTo(0, py);
          ctx.lineTo(size.w, py);
        }
        ctx.stroke();
      }
    }

    // axes
    const ax = pr.sx(0);
    const ay = pr.sy(0);
    const lwa = Math.max(1, Math.round(1.5 * dpr));
    ctx.lineWidth = lwa / dpr;
    ctx.strokeStyle = col.axis;
    ctx.beginPath();
    if (ay >= 0 && ay <= size.h) {
      ctx.moveTo(0, crisp(ay, lwa));
      ctx.lineTo(size.w, crisp(ay, lwa));
    }
    if (ax >= 0 && ax <= size.w) {
      ctx.moveTo(crisp(ax, lwa), 0);
      ctx.lineTo(crisp(ax, lwa), size.h);
    }
    ctx.stroke();

    // tick labels (clamped to the edges when an axis scrolls off)
    ctx.font = `11px ${MONO}`;
    ctx.lineJoin = 'round';
    const halo = (t: string, x: number, y: number) => {
      ctx.lineWidth = 4;
      ctx.strokeStyle = col.canvas;
      ctx.strokeText(t, x, y);
      ctx.fillStyle = col.axisLabel;
      ctx.fillText(t, x, y);
    };
    if (axisLabels) {
      const ly = Math.max(4, Math.min(size.h - 18, ay + 6));
      ctx.textAlign = 'center';
      ctx.textBaseline = 'top';
      for (let x = Math.ceil(view.xmin / step) * step; x <= view.xmax; x += step) {
        if (Math.abs(x) < step / 2) continue;
        const px = pr.sx(x);
        if (px < 12 || px > size.w - 12) continue;
        halo(tickLabel(x, step), px, ly);
      }
      const leftSide = ax > 40;
      const lx = Math.max(6, Math.min(size.w - 6, ax + (leftSide ? -6 : 6)));
      ctx.textAlign = leftSide && ax <= size.w ? 'right' : 'left';
      ctx.textBaseline = 'middle';
      for (let y = Math.ceil(view.ymin / ystep) * ystep; y <= view.ymax; y += ystep) {
        if (Math.abs(y) < ystep / 2) continue;
        const py = pr.sy(y);
        if (py < 10 || py > size.h - 10) continue;
        halo(tickLabel(y, ystep), lx, py);
      }
      if (ax >= 0 && ax <= size.w && ay >= 0 && ay <= size.h) {
        ctx.textAlign = 'right';
        ctx.textBaseline = 'top';
        halo('0', ax - 5, ay + 6);
      }
    }

    const slotColor = (l: Layer) => (l.slot ? (col.curves[(l.slot - 1) % 8] ?? col.neutral) : col.neutral);
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';

    // inequality fills
    for (const l of layers) {
      if (l.hidden || l.result.fills.length === 0) continue;
      ctx.globalAlpha = col.fillOpacity;
      ctx.fillStyle = slotColor(l);
      ctx.beginPath();
      for (const ring of l.result.fills) {
        strokeFlat(ctx, pr, ring);
        ctx.closePath();
      }
      ctx.fill('evenodd');
    }
    ctx.globalAlpha = 1;

    // ghosts (history overlay): 2px dotted at 40%
    for (const l of ghosts) {
      if (l.hidden) continue;
      ctx.globalAlpha = 0.45;
      ctx.strokeStyle = slotColor(l);
      ctx.lineWidth = 2;
      ctx.setLineDash([0.1, 5]);
      ctx.beginPath();
      for (const pl of l.result.polylines) strokeFlat(ctx, pr, pl);
      ctx.stroke();
      ctx.fillStyle = slotColor(l);
      const pts = l.result.points;
      for (let i = 0; i + 1 < pts.length; i += 2) {
        ctx.beginPath();
        ctx.arc(pr.sx(pts[i]!), pr.sy(pts[i + 1]!), 3, 0, Math.PI * 2);
        ctx.fill();
      }
    }
    ctx.globalAlpha = 1;
    ctx.setLineDash([]);

    // curves
    for (const l of layers) {
      if (l.hidden || l.result.polylines.length === 0) continue;
      const helper = l.result.kind === 'regression';
      const w = l.id === activeId || trace?.id === l.id ? 4 : helper ? 1.75 : 2.5;
      ctx.strokeStyle = slotColor(l);
      ctx.lineWidth = w;
      ctx.setLineDash(l.result.strict ? dash('dashed', 2.5) : dash(l.lineStyle, w));
      ctx.beginPath();
      for (const pl of l.result.polylines) strokeFlat(ctx, pr, pl);
      ctx.stroke();
    }
    ctx.setLineDash([]);

    // points: 6px dot with a 2px canvas ring
    for (const l of layers) {
      const pts = l.result.points;
      if (l.hidden || pts.length < 2) continue;
      for (let i = 0; i + 1 < pts.length; i += 2) {
        const px = pr.sx(pts[i]!);
        const py = pr.sy(pts[i + 1]!);
        if (px < -10 || py < -10 || px > size.w + 10 || py > size.h + 10) continue;
        ctx.beginPath();
        ctx.arc(px, py, 4, 0, Math.PI * 2);
        ctx.fillStyle = col.canvas;
        ctx.fill();
        ctx.beginPath();
        ctx.arc(px, py, l.id === activeId ? 4 : 3, 0, Math.PI * 2);
        ctx.fillStyle = slotColor(l);
        ctx.fill();
      }
    }

    // POIs: grey dots, accent when hovered/open; labelled ones show their coordinates
    for (const p of poiItems) {
      const hot = p.key === hoverPoi || p.key === openPoi;
      ctx.beginPath();
      ctx.arc(p.sx, p.sy, (hot ? 5.5 : 4.5) + 2, 0, Math.PI * 2);
      ctx.fillStyle = col.canvas;
      ctx.fill();
      ctx.beginPath();
      ctx.arc(p.sx, p.sy, hot ? 5.5 : 4.5, 0, Math.PI * 2);
      ctx.fillStyle = hot ? col.poiHover : col.poi;
      ctx.fill();
      if (labels.includes(p.key)) {
        ctx.font = `12px ${MONO}`;
        ctx.textAlign = 'left';
        ctx.textBaseline = 'bottom';
        const t = coord(p.poi.x, p.poi.y);
        ctx.lineWidth = 4;
        ctx.strokeStyle = col.canvas;
        ctx.strokeText(t, p.sx + 8, p.sy - 6);
        ctx.fillStyle = col.trace;
        ctx.fillText(t, p.sx + 8, p.sy - 6);
      }
    }

    // trace: dashed vertical guide + ring in the curve colour
    if (trace && traceLayer) {
      const px = pr.sx(trace.x);
      ctx.globalAlpha = 0.25;
      ctx.strokeStyle = col.trace;
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(crisp(px, 1), 0);
      ctx.lineTo(crisp(px, 1), size.h);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.globalAlpha = 1;
      if (trace.y != null) {
        const py = pr.sy(trace.y);
        ctx.beginPath();
        ctx.arc(px, py, 6, 0, Math.PI * 2);
        ctx.fillStyle = col.canvas;
        ctx.fill();
        ctx.lineWidth = 2.5;
        ctx.strokeStyle = slotColor(traceLayer);
        ctx.stroke();
      }
    }
  }

  // ------------------------------------------------------------------ chips + tooltip geometry
  const rangeDigits = (span: number) => Math.max(0, Math.min(8, 1 - Math.floor(Math.log10(span / 10))));
  const xr = $derived(view ? `x ${fmt(view.xmin, rangeDigits(view.xmax - view.xmin))} to ${fmt(view.xmax, rangeDigits(view.xmax - view.xmin))}` : '');
  const yr = $derived(view ? `y ${fmt(view.ymin, rangeDigits(view.ymax - view.ymin))} to ${fmt(view.ymax, rangeDigits(view.ymax - view.ymin))}` : '');
  const tracePos = $derived.by(() => {
    if (!trace || !view || size.w <= 0) return null;
    const pr = new Projection(view, size);
    const sx = pr.sx(trace.x);
    const sy = trace.y == null ? size.h / 2 : pr.sy(trace.y);
    const left = sx + 230 > size.w ? sx - 14 - 220 : sx + 14;
    const top = Math.max(8, Math.min(size.h - 64, sy + 14));
    return { left, top };
  });
  const popPos = $derived.by(() => {
    if (!openItem) return null;
    const right = openItem.sx + 22 + 292 <= size.w;
    const x = right ? openItem.sx + 18 : openItem.sx - 18 - 292;
    const y = Math.max(8, Math.min(size.h - 300, openItem.sy - 31));
    return { x: Math.max(8, x), y, side: right ? ('right' as const) : ('left' as const) };
  });
  const traceColor = $derived(traceLayer?.slot ? `var(--u-curve-${traceLayer.slot})` : 'var(--u-ink-3)');
</script>

<div
  bind:this={wrap}
  class="graph-wrap relative h-full min-h-0 w-full select-none overflow-hidden bg-canvas"
  data-testid="graph-canvas"
  data-view={view ? JSON.stringify(view) : ''}
>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (role=application is interactive) -->
  <div
    class="surface absolute inset-0 touch-none outline-none {dragging ? 'cursor-grabbing' : 'cursor-grab'}"
    role="application"
    aria-label={label}
    aria-roledescription="graph"
    aria-describedby={description ? `desc-${uid}` : undefined}
    tabindex="0"
    bind:this={surface}
    {onpointerdown}
    {onpointermove}
    {onpointerup}
    onpointercancel={onpointerup}
    onpointerleave={() => {
      if (!trace?.kbd) trace = null;
    }}
    {onkeydown}
    onblur={() => {
      if (trace?.kbd) trace = null;
    }}
  >
    <canvas bind:this={canvas} class="absolute inset-0 h-full w-full touch-none" aria-hidden="true"></canvas>
  </div>
  <div class="focus-ring pointer-events-none absolute inset-0" aria-hidden="true"></div>

  {#if refetching}<div class="progress pointer-events-none absolute inset-x-0 top-0 h-0.5" aria-hidden="true"></div>{/if}

  <!-- POI hit targets: real buttons so Tab cycles dots in x order and Enter opens the explanation -->
  {#each poiItems as p (p.key)}
    <button
      type="button"
      class="poi-hit absolute h-4 w-4 -translate-x-1/2 -translate-y-1/2 rounded-full"
      style="left: {p.sx}px; top: {p.sy}px"
      data-poi={p.key}
      data-kind={p.poi.kind}
      aria-label={p.label}
      aria-expanded={openPoi === p.key}
      aria-haspopup="dialog"
      onpointerenter={() => (hoverPoi = p.key)}
      onpointerleave={() => (hoverPoi = null)}
      onfocus={() => (hoverPoi = p.key)}
      onblur={() => (hoverPoi = null)}
      onclick={() => (openPoi = openPoi === p.key ? null : p.key)}
    ></button>
  {/each}

  {#if openItem && popPos}
    <PoiPopover
      poi={openItem.poi}
      curve={openItem.layer.text}
      other={textOf(openItem.poi.with_id)}
      x={popPos.x}
      y={popPos.y}
      side={popPos.side}
      labelled={labels.includes(openItem.key)}
      onlabel={() => toggleLabel(openItem.key)}
      oncopy={() => copyPoi(openItem)}
      onclose={() => closePoi()}
    />
  {/if}

  {#if trace && traceLayer && tracePos}
    <div
      class="pointer-events-none absolute z-10 max-w-[220px] rounded-lg border border-line-strong bg-surface px-2.5 py-1.5 text-xs shadow-[var(--shadow-2)]"
      style="left: {tracePos.left}px; top: {tracePos.top}px"
      data-testid="trace-tooltip"
    >
      <p class="flex items-center gap-1.5 truncate text-ink-2">
        <i class="inline-block h-2 w-2 shrink-0 rounded-full" style="background: {traceColor}"></i><span class="truncate">{traceLayer.text}</span>
      </p>
      <p class="num mt-0.5 font-semibold">{trace.y == null ? `x = ${fmt(trace.x, 2)}, undefined` : coord(trace.x, trace.y)}</p>
    </div>
  {/if}

  {#if legend}
    <div class="absolute left-3 top-3 z-10">{@render legend()}</div>
  {:else if chips && view}
    <div class="pointer-events-none absolute left-3 top-3 flex flex-wrap gap-1.5" data-testid="canvas-chips">
      <span class="chip num">{xr}</span>
      <span class="chip num">{yr}</span>
      {#if elapsedMs != null}<span class="chip">Evaluated in {elapsedMs} ms</span>{/if}
      {#if truncated}<span class="chip chip-warn">Partial result, some curves simplified</span>{/if}
    </div>
  {/if}

  {#if banner}<div class="absolute inset-x-0 top-12 z-10 flex justify-center px-3">{@render banner()}</div>{/if}
  {#if center}<div class="pointer-events-none absolute inset-0 grid place-items-center">{@render center()}</div>{/if}

  <div class="absolute bottom-3 right-3 flex flex-col items-end gap-2">
    <div class="zoom flex flex-col overflow-hidden rounded-[10px] border border-line bg-surface shadow-[var(--shadow-2)]" role="group" aria-label="Zoom">
      <button type="button" class="zbtn" aria-label="Zoom in" title="Zoom in +" onclick={() => zoomBy(1.25)}>
        <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M7 2v10M2 7h10" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" /></svg>
      </button>
      <button type="button" class="zbtn border-t border-line" aria-label="Zoom out" title="Zoom out -" onclick={() => zoomBy(0.8)}>
        <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M2 7h10" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" /></svg>
      </button>
      <button type="button" class="zbtn border-t border-line text-accent" aria-label="Reset view" title="Reset view Home" onclick={reset}>
        <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true"><path d="M2.5 7.5 8 3l5.5 4.5V13a.5.5 0 0 1-.5.5h-3.2V10H6.2v3.5H3a.5.5 0 0 1-.5-.5z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" /></svg>
      </button>
    </div>
    {@render corner?.()}
  </div>

  {#if bottomLeft}
    <div class="absolute bottom-3 left-3">{@render bottomLeft()}</div>
  {:else if showDescription && description}
    <div class="absolute bottom-3 left-3 {compact ? 'max-w-[calc(100%-80px)]' : 'max-w-[min(520px,calc(100%-80px))]'}">
      {#if descriptionOpen}
        <div class="desc flex items-start gap-2 rounded-[10px] border border-line px-3.5 py-2.5 text-sm shadow-[var(--shadow-1)]">
          <p class="min-w-0 flex-1 leading-[22px]">
            <strong class="mr-1.5 font-semibold">Description</strong><span id="desc-{uid}" data-testid="graph-description">{description}</span>
          </p>
          <button type="button" class="u-btn u-btn-ghost -mr-1 h-6 w-6 shrink-0 px-0" aria-expanded="true" aria-label="Hide description (Alt D)" onclick={() => (descriptionOpen = false)}>
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M2 3.5 5 6.5 8 3.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg>
          </button>
        </div>
      {:else}
        <button
          type="button"
          class="chip pointer-events-auto gap-1.5 text-ink-2 shadow-[var(--shadow-1)] hover:text-ink"
          aria-expanded="false"
          aria-keyshortcuts={descriptionKey ? descriptionKey.replace(/\s+|\+/g, '+') : undefined}
          data-testid="description-pill"
          onclick={() => (descriptionOpen = true)}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M2 6.5 5 3.5 8 6.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg>
          <span class="font-semibold">Description</span>{#if descriptionKey}<span class="text-ink-3" aria-hidden="true">· {descriptionKey}</span>{/if}
        </button>
        <span id="desc-{uid}" class="sr-only" data-testid="graph-description">{description}</span>
      {/if}
    </div>
  {/if}
  <div class="sr-only" aria-live="polite">{announced}</div>
</div>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    height: 26px;
    padding: 0 10px;
    border-radius: 13px;
    background: var(--u-surface);
    border: 1px solid var(--u-line);
    font-size: 12px;
    color: var(--u-ink-3);
    white-space: nowrap;
  }
  .chip-warn {
    background: var(--u-warn-soft);
    color: color-mix(in srgb, var(--u-warn) 70%, var(--u-ink));
    border-color: transparent;
  }
  .desc {
    background: color-mix(in srgb, var(--u-surface) 90%, transparent);
    backdrop-filter: blur(6px);
  }
  .zbtn {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    color: var(--u-ink-2);
    transition: background-color 90ms;
  }
  .zbtn.text-accent {
    color: var(--u-accent);
  }
  .zbtn:hover {
    background: var(--u-surface-2);
  }
  .zbtn:focus-visible {
    outline-offset: -2px;
  }
  .poi-hit:focus-visible {
    outline: 2px solid var(--u-focus);
    outline-offset: 2px;
  }
  .surface:focus-visible + .focus-ring {
    box-shadow: inset 0 0 0 2px var(--u-focus);
  }
  .progress {
    background: linear-gradient(90deg, transparent, var(--u-accent), transparent);
    background-size: 40% 100%;
    background-repeat: no-repeat;
    animation: slide 900ms linear infinite;
  }
  @keyframes slide {
    from {
      background-position: -40% 0;
    }
    to {
      background-position: 140% 0;
    }
  }
</style>
