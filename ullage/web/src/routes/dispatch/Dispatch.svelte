<script lang="ts">
  import { tick } from 'svelte';
  import { api, ApiError, reason, unwrap } from '../../lib/api/client';
  import type { DispatchBoard, Evaluation, Lane, Load, ProductCode } from '../../lib/api/types';
  import { Resource } from '../../lib/stores/resource.svelte';
  import { session } from '../../lib/stores/session.svelte';
  import { toasts } from '../../lib/stores/toast.svelte';
  import { router } from '../../lib/router.svelte';
  import { dayHm, dur, gal, hm, perGal } from '../../lib/format';
  import Button from '../../lib/components/Button.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import Kbd from '../../lib/components/Kbd.svelte';
  import LoadCard from './LoadCard.svelte';
  import EvalPanel from './EvalPanel.svelte';
  import WhyPanel from './WhyPanel.svelte';
  import { Evaluator } from './evaluator.svelte';
  import {
    LABEL_W,
    LANE_H,
    MIN,
    PX_PER_HOUR,
    PX_PER_MIN,
    announcement,
    capacityLabel,
    evalRequest,
    iso,
    loadMinutes,
    minutesBetween,
  } from './board';

  type Drag = {
    load: Load;
    from: 'tray' | 'lane';
    mode: 'pointer' | 'keyboard';
    started: boolean;
    startX: number;
    startY: number;
    grabX: number;
    pointerX: number;
    pointerY: number;
    laneIdx: number | null;
    startMin: number | null;
  };

  const board = new Resource<DispatchBoard>(() => unwrap(api.GET('/api/dispatch/board')));
  const evaluator = new Evaluator(150);

  let trayFilter = $state<'all' | ProductCode>('all');
  let selectedId = $state<number | null>(null);
  let whyId = $state<number | null>(null);
  let whyVersion = $state(0);
  let drag = $state<Drag | null>(null);
  let pending = $state<number[]>([]);
  let lastEval = $state<Record<number, Evaluation>>({});
  let popoverFor = $state<number | null>(null);
  let suggesting = $state(false);
  let liveText = $state('');
  let refreshTimer: ReturnType<typeof setTimeout> | undefined;

  let scroller: HTMLDivElement | null = $state(null);
  let tracks: HTMLDivElement[] = $state([]);
  let ghostEl: HTMLDivElement | null = $state(null);
  let view = $state({ left: 0, width: 800 });
  function onScroll() {
    if (scroller) view = { left: scroller.scrollLeft, width: scroller.clientWidth - LABEL_W };
  }
  $effect(() => {
    if (!scroller) return;
    onScroll();
    const ro = new ResizeObserver(onScroll);
    ro.observe(scroller);
    return () => ro.disconnect();
  });
  const POP_W = 264;
  /** x (track coords) for a popover next to a card, flipped left when it would leave the visible area */
  function popX(cardX: number, cardW: number) {
    const right = cardX + cardW + 8;
    if (right + POP_W <= view.left + view.width) return right;
    const left = cardX - POP_W - 8;
    return left >= view.left ? left : Math.max(view.left + 4, Math.min(right, view.left + view.width - POP_W - 4));
  }

  $effect(() => {
    void session.epoch;
    void board.load();
  });

  const data = $derived(board.data);
  const fromMs = $derived(data ? Date.parse(data.window.from) : 0);
  const toMs = $derived(data ? Date.parse(data.window.to) : 0);
  const totalMin = $derived(Math.max(0, (toMs - fromMs) / MIN));
  const trackW = $derived(totalMin * PX_PER_MIN);
  const nowMs = $derived(data ? Date.parse(data.now) : 0);
  const snap = $derived(data?.snap_minutes || 15);
  const hoursList = $derived(Array.from({ length: Math.round(totalMin / 60) }, (_, i) => i));
  const xOf = (ms: number) => ((ms - fromMs) / MIN) * PX_PER_MIN;

  const lanes = $derived(data?.lanes ?? []);
  const unassigned = $derived(data?.unassigned ?? []);
  const tray = $derived(trayFilter === 'all' ? unassigned : unassigned.filter((l) => l.product.code === trayFilter));
  const placedCount = $derived(lanes.reduce((s, l) => s + l.loads.length, 0));
  const placedGallons = $derived(lanes.reduce((s, l) => s + l.loads.reduce((a, x) => a + x.gallons, 0), 0));
  const failing = $derived(lanes.reduce((s, l) => s + l.loads.filter((x) => x.check_status === 'red').length, 0));
  // Gallon-weighted average of API landed prices (presentation summary only).
  const avgLanded = $derived.by(() => {
    let g = 0;
    let m = 0;
    for (const l of lanes)
      for (const x of l.loads) {
        g += x.gallons;
        m += x.landed_micros * x.gallons;
      }
    return g ? Math.round(m / g) : null;
  });

  function findLoad(id: number | null): { load: Load; laneIdx: number | null } | null {
    if (id == null || !data) return null;
    for (let i = 0; i < data.lanes.length; i++) {
      const f = data.lanes[i]!.loads.find((l) => l.id === id);
      if (f) return { load: f, laneIdx: i };
    }
    const u = data.unassigned.find((l) => l.id === id);
    return u ? { load: u, laneIdx: null } : null;
  }

  // ---- ghost geometry -------------------------------------------------------------------
  const ghostEval = $derived(
    drag && drag.laneIdx != null && drag.startMin != null && evaluator.result?.trip && evaluator.resultKey.startsWith(`${drag.load.id}|`)
      ? evaluator.result
      : null,
  );
  const ghostMin = $derived(drag ? loadMinutes(drag.load, ghostEval ?? lastEval[drag.load.id] ?? null) : 0);
  const ghostStartMs = $derived(drag && drag.startMin != null ? fromMs + drag.startMin * MIN : null);
  const ghostLane = $derived(drag && drag.laneIdx != null ? (lanes[drag.laneIdx] ?? null) : null);
  const collision = $derived.by(() => {
    if (!drag || !ghostLane || ghostStartMs == null) return false;
    const a = ghostStartMs;
    const b = a + ghostMin * MIN;
    return ghostLane.loads.some((l) => {
      if (l.id === drag!.load.id || !l.start_at || !l.end_at) return false;
      return Date.parse(l.start_at) < b && Date.parse(l.end_at) > a;
    });
  });
  const beforeNow = $derived(ghostStartMs != null && ghostStartMs < nowMs);
  const blockingIssue = $derived(
    ghostEval && !evaluator.pending ? (ghostEval.issues.find((i) => i.blocking) ?? null) : null,
  );
  const ghostValid = $derived(!!drag && ghostLane != null && ghostStartMs != null && !collision && !beforeNow && !blockingIssue);
  const invalidReason = $derived(
    !drag || !ghostLane
      ? ''
      : beforeNow
        ? 'Starts before now'
        : collision
          ? 'Overlaps another load on this truck'
          : (blockingIssue?.message ?? ''),
  );

  // Live evaluation while dragging (debounced 150 ms in Evaluator).
  $effect(() => {
    if (!drag || !drag.started || drag.laneIdx == null || ghostStartMs == null) return;
    const lane = lanes[drag.laneIdx];
    if (!lane) return;
    evaluator.request(evalRequest(drag.load, lane.truck.id, ghostStartMs));
  });

  // Screen-reader announcement for keyboard moves (debounced 300 ms).
  $effect(() => {
    if (!drag || drag.mode !== 'keyboard' || !ghostLane || ghostStartMs == null) return;
    const text =
      announcement(drag.load.code, ghostLane.truck.code, ghostStartMs, evaluator.pending ? null : ghostEval, evaluator.failed && !evaluator.pending) +
      (invalidReason ? ` Can't drop: ${invalidReason}.` : '');
    const t = setTimeout(() => (liveText = text), 300);
    return () => clearTimeout(t);
  });

  function snapMin(min: number) {
    return Math.round(min / snap) * snap;
  }
  function clampStart(min: number, dur: number) {
    return Math.max(0, Math.min(Math.max(0, totalMin - Math.min(dur, totalMin)), min));
  }

  function targetFromPointer(x: number, y: number, grabX: number): { laneIdx: number | null; startMin: number | null } {
    for (let i = 0; i < tracks.length; i++) {
      const el = tracks[i];
      if (!el) continue;
      const r = el.getBoundingClientRect();
      const sr = scroller?.getBoundingClientRect();
      if (y >= r.top && y <= r.bottom && x >= Math.max(r.left, (sr?.left ?? 0) + LABEL_W) && x <= Math.min(r.right, sr?.right ?? Infinity)) {
        const min = (x - grabX - r.left) / PX_PER_MIN;
        return { laneIdx: i, startMin: clampStart(snapMin(min), ghostMin) };
      }
    }
    return { laneIdx: null, startMin: null };
  }

  // ---- pointer drag ----------------------------------------------------------------------
  function onCardPointerDown(e: PointerEvent, load: Load, from: 'tray' | 'lane') {
    if (e.button !== 0 || drag) return;
    const el = e.currentTarget as HTMLElement;
    el.focus({ preventScroll: true });
    const rect = el.getBoundingClientRect();
    const grab = from === 'tray' ? Math.min(e.clientX - rect.left, 40) : e.clientX - rect.left;
    drag = {
      load,
      from,
      mode: 'pointer',
      started: false,
      startX: e.clientX,
      startY: e.clientY,
      grabX: grab,
      pointerX: e.clientX,
      pointerY: e.clientY,
      laneIdx: null,
      startMin: null,
    };
    try {
      el.setPointerCapture(e.pointerId);
    } catch {
      /* synthetic events may not support capture */
    }
    window.addEventListener('pointermove', onPointerMove);
    window.addEventListener('pointerup', onPointerUp, { once: true });
    window.addEventListener('pointercancel', onPointerCancel, { once: true });
  }

  function onPointerMove(e: PointerEvent) {
    if (!drag || drag.mode !== 'pointer') return;
    if (!drag.started) {
      if (Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) < 4) return;
      if (drag.load.status !== 'planned') return;
      drag.started = true;
      popoverFor = null;
      evaluator.reset();
    }
    drag.pointerX = e.clientX;
    drag.pointerY = e.clientY;
    const t = targetFromPointer(e.clientX, e.clientY, drag.grabX);
    drag.laneIdx = t.laneIdx;
    drag.startMin = t.startMin;
    if (scroller) {
      const sr = scroller.getBoundingClientRect();
      if (e.clientX > sr.right - 40) scroller.scrollLeft += 16;
      else if (e.clientX < sr.left + LABEL_W + 30 && e.clientX > sr.left) scroller.scrollLeft -= 16;
    }
  }

  function cleanupPointer() {
    window.removeEventListener('pointermove', onPointerMove);
    window.removeEventListener('pointerup', onPointerUp);
    window.removeEventListener('pointercancel', onPointerCancel);
  }
  function onPointerCancel() {
    cleanupPointer();
    drag = null;
    evaluator.reset();
  }
  function onPointerUp() {
    cleanupPointer();
    const d = drag;
    if (!d || d.mode !== 'pointer') return;
    if (!d.started) {
      drag = null;
      select(d.load.id, true);
      return;
    }
    void drop();
  }

  // ---- commit ---------------------------------------------------------------------------
  async function drop() {
    const d = drag;
    if (!d || !data) return;
    if (!ghostValid || !ghostLane || ghostStartMs == null) {
      const why = ghostLane ? invalidReason : '';
      drag = null;
      if (why) toasts.warn(`${d.load.code} can't go there. ${why}.`);
      evaluator.reset();
      return;
    }
    const lane = ghostLane;
    const startMs = ghostStartMs;
    const minutes = ghostMin;
    drag = null;
    await place(d.load, lane, startMs, minutes);
  }

  async function place(load: Load, lane: Lane, startMs: number, minutes: number) {
    if (!data) return;
    const snapshot = $state.snapshot(data) as DispatchBoard;
    const finalEval = evaluator.now(evalRequest(load, lane.truck.id, startMs));
    // optimistic placement
    removeEverywhere(load.id);
    const optimistic: Load = { ...load, truck_id: lane.truck.id, start_at: iso(startMs), end_at: iso(startMs + minutes * MIN) };
    insertIntoLane(optimistic);
    pending = [...pending, load.id];
    selectedId = load.id;
    try {
      const updated = await unwrap(
        api.PATCH('/api/loads/{loadId}', {
          params: { path: { loadId: load.id } },
          body: { version: load.version, truck_id: lane.truck.id, start_at: iso(startMs) },
        }),
      );
      const ev = await finalEval;
      removeEverywhere(load.id);
      if (updated.truck_id == null) data.unassigned.push(updated);
      else insertIntoLane(updated);
      if (ev) {
        lastEval[load.id] = ev;
        const l = data.lanes.find((x) => x.truck.id === lane.truck.id);
        if (l) {
          l.used_minutes = ev.shift.used_minutes;
          l.shift_severity = ev.shift.severity;
        }
        popoverFor = load.id;
        toasts.success(`${load.code} placed on ${lane.truck.code} at ${hm(new Date(startMs))}`);
      } else {
        toasts.warn('Placed without a check. Retry the evaluation from the load menu.', {
          label: 'Retry',
          run: () => void retryEval(load.id),
        });
      }
      liveText = `${load.code} placed on ${lane.truck.code} at ${hm(new Date(startMs))}.`;
      whyVersion++;
      scheduleRefresh();
    } catch (e) {
      board.set(snapshot);
      const msg = e instanceof ApiError && e.status === 409 ? e.message : reason(e);
      toasts.error(`${load.code} wasn't placed. ${msg}`, { label: 'Reload board', run: () => void board.load() });
      liveText = `${load.code} wasn't placed. ${msg}`;
    } finally {
      pending = pending.filter((x) => x !== load.id);
      await tick();
      document.querySelector<HTMLElement>(`[data-load="${load.id}"]`)?.focus({ preventScroll: true });
    }
  }

  async function retryEval(id: number) {
    const f = findLoad(id);
    if (!f || f.laneIdx == null || !f.load.start_at) return;
    const lane = lanes[f.laneIdx]!;
    const ev = await evaluator.now(evalRequest(f.load, lane.truck.id, Date.parse(f.load.start_at)));
    if (ev) {
      lastEval[id] = ev;
      popoverFor = id;
    } else toasts.error('Check unavailable. Try again in a moment.');
  }

  function removeEverywhere(id: number) {
    if (!data) return;
    data.unassigned = data.unassigned.filter((l) => l.id !== id);
    for (const l of data.lanes) l.loads = l.loads.filter((x) => x.id !== id);
  }
  function insertIntoLane(load: Load) {
    const lane = data?.lanes.find((l) => l.truck.id === load.truck_id);
    if (!lane) {
      data?.unassigned.push(load);
      return;
    }
    lane.loads = [...lane.loads, load].sort((a, b) => Date.parse(a.start_at ?? '') - Date.parse(b.start_at ?? ''));
  }
  function scheduleRefresh() {
    clearTimeout(refreshTimer);
    refreshTimer = setTimeout(() => void board.load(), 1500);
  }

  async function unassign(load: Load) {
    if (!data || load.status !== 'planned' || load.truck_id == null || !load.start_at) return;
    const prev = { truck: load.truck_id, start: load.start_at };
    const snapshot = $state.snapshot(data) as DispatchBoard;
    removeEverywhere(load.id);
    data.unassigned.unshift({ ...load, truck_id: null, start_at: null, end_at: null });
    try {
      const u = await unwrap(
        api.PATCH('/api/loads/{loadId}', { params: { path: { loadId: load.id } }, body: { version: load.version, truck_id: null, start_at: null } }),
      );
      removeEverywhere(load.id);
      if (u.truck_id == null) data.unassigned.unshift(u);
      else insertIntoLane(u);
      delete lastEval[load.id];
      popoverFor = null;
      toasts.info(`${load.code} moved back to the tray.`, {
        label: 'Undo',
        run: async () => {
          try {
            const back = await unwrap(
              api.PATCH('/api/loads/{loadId}', { params: { path: { loadId: load.id } }, body: { version: u.version, truck_id: prev.truck, start_at: prev.start } }),
            );
            removeEverywhere(load.id);
            insertIntoLane(back);
            toasts.success(`${load.code} is back on the board.`);
          } catch (e) {
            toasts.error(`Couldn't undo. ${reason(e)}`);
          }
        },
      });
      scheduleRefresh();
    } catch (e) {
      board.set(snapshot);
      toasts.error(`${load.code} wasn't moved. ${reason(e)}`);
    }
  }

  async function suggest() {
    suggesting = true;
    try {
      const r = await unwrap(api.POST('/api/loads/suggest'));
      if (r.created.length) toasts.success(`Added ${r.created.length} suggested ${r.created.length === 1 ? 'load' : 'loads'} to the tray.`);
      else toasts.info('All reorder windows are covered. No loads to place.');
      if (r.tanks_uncovered > 0) toasts.warn(`${r.tanks_uncovered} tanks in a reorder window have no allocation left. Review contracts in Setup.`);
      if (data) {
        const known = new Set(data.unassigned.map((l) => l.id));
        for (const l of r.created) if (!known.has(l.id) && l.truck_id == null) data.unassigned.push(l);
      }
      scheduleRefresh();
    } catch (e) {
      toasts.error(`Couldn't suggest loads. ${reason(e)}`);
    } finally {
      suggesting = false;
    }
  }

  // ---- selection, keyboard ---------------------------------------------------------------
  function select(id: number, openWhy: boolean) {
    selectedId = id;
    if (popoverFor !== id) popoverFor = null;
    if (openWhy) whyId = id;
    else if (whyId != null) whyId = id;
  }

  function pickUp(load: Load) {
    if (load.status !== 'planned') {
      toasts.info(`${load.code} is ${load.status} and can't be moved.`);
      return;
    }
    const f = findLoad(load.id);
    let laneIdx = 0;
    let startMin = clampStart(Math.ceil((nowMs - fromMs) / MIN / snap) * snap, loadMinutes(load));
    if (f && f.laneIdx != null && load.start_at) {
      laneIdx = f.laneIdx;
      startMin = minutesBetween(fromMs, load.start_at);
    }
    popoverFor = null;
    evaluator.reset();
    drag = { load, from: f?.laneIdx != null ? 'lane' : 'tray', mode: 'keyboard', started: true, startX: 0, startY: 0, grabX: 0, pointerX: 0, pointerY: 0, laneIdx, startMin };
    liveText = `Picked up ${load.code}. Arrow keys move by 15 minutes or one lane, Enter places, Escape cancels.`;
    void tick().then(() => ghostEl?.scrollIntoView({ block: 'nearest', inline: 'nearest' }));
  }

  function cancelDrag() {
    const id = drag?.load.id;
    drag = null;
    evaluator.reset();
    liveText = 'Move cancelled.';
    if (id != null) void tick().then(() => document.querySelector<HTMLElement>(`[data-load="${id}"]`)?.focus());
  }

  function onBoardKeydown(e: KeyboardEvent) {
    if (drag && drag.mode === 'keyboard') {
      const step = e.shiftKey ? 60 : snap;
      let handled = true;
      if (e.key === 'ArrowLeft') drag.startMin = clampStart((drag.startMin ?? 0) - step, ghostMin);
      else if (e.key === 'ArrowRight') drag.startMin = clampStart((drag.startMin ?? 0) + step, ghostMin);
      else if (e.key === 'ArrowUp') drag.laneIdx = Math.max(0, (drag.laneIdx ?? 0) - 1);
      else if (e.key === 'ArrowDown') drag.laneIdx = Math.min(lanes.length - 1, (drag.laneIdx ?? 0) + 1);
      else if (e.key === 'Enter' || e.key === ' ') void drop();
      else if (e.key === 'Escape') cancelDrag();
      else handled = false;
      if (handled) {
        e.preventDefault();
        e.stopPropagation();
        void tick().then(() => ghostEl?.scrollIntoView({ block: 'nearest', inline: 'nearest' }));
      }
      return;
    }
    if (drag && e.key === 'Escape') {
      cleanupPointer();
      cancelDrag();
      return;
    }
    const cardEl = (e.target as HTMLElement).closest<HTMLElement>('[data-load]');
    if (!cardEl) return;
    const f = findLoad(Number(cardEl.dataset.load));
    if (!f) return;
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      pickUp(f.load);
    } else if (e.key === 'Delete' || e.key === 'Backspace') {
      e.preventDefault();
      void unassign(f.load);
    } else if (e.key === 'w') {
      e.preventDefault();
      select(f.load.id, true);
    } else if (e.key === 'Escape' && popoverFor != null) {
      popoverFor = null;
    }
  }

  function overOf(id: number): number[] {
    const ev = drag?.load.id === id ? ghostEval : lastEval[id];
    return ev ? ev.compartments.filter((c) => c.over_by_gal > 0).map((c) => c.position) : [];
  }
  function laneWidthOf(l: Load): number {
    return Math.max(24, loadMinutes(l) * PX_PER_MIN);
  }
  function popoverEval(id: number) {
    return lastEval[id] ?? null;
  }
  const shiftColor: Record<string, string> = { green: 'var(--u-ok)', amber: 'var(--u-warn)', red: 'var(--u-danger)' };
</script>

<div class="flex min-h-0 flex-1 flex-col">
  <div class="flex h-[52px] shrink-0 items-center gap-3 px-5">
    <h1 class="mr-2 text-lg font-[650]">Dispatch Board</h1>
    {#if data}
      <span class="u-chip num h-7">{dayHm(data.window.from)} → {dayHm(data.window.to)}</span>
    {/if}
    <div class="flex-1"></div>
    <ul class="mr-2 flex items-center gap-3 text-xs text-ink-2" aria-label="Legend">
      <li class="flex items-center gap-1.5"><i class="h-2 w-2 rounded-full bg-ok"></i>Safe</li>
      <li class="flex items-center gap-1.5"><i class="h-2 w-2 rounded-full bg-warn"></i>Tight</li>
      <li class="flex items-center gap-1.5"><i class="h-2 w-2 rounded-full bg-danger"></i>Fails</li>
    </ul>
    <Button loading={suggesting} onclick={suggest}>Auto-suggest loads</Button>
    <Button variant="primary" onclick={() => router.go('/loads?status=planned')}>Review plan</Button>
  </div>

  {#if board.error && !data}
    <div class="px-5"><ErrorPanel message="Couldn't load the plan. {board.error}" onretry={() => board.load()} /></div>
  {:else}
    <div class="flex min-h-0 flex-1 gap-3 px-5 pb-4">
      <!-- Tray -->
      <aside class="u-card flex w-[272px] shrink-0 flex-col gap-2 p-3" aria-labelledby="tray-h">
        <div class="flex items-baseline justify-between">
          <h2 id="tray-h" class="text-sm font-semibold">Unassigned loads</h2>
          <span class="num text-xs text-ink-3" aria-label="{unassigned.length} unassigned">{unassigned.length}</span>
        </div>
        <div class="flex gap-1" role="group" aria-label="Filter tray by product">
          {#each [{ v: 'all', l: 'All' }, { v: 'regular', l: 'Reg' }, { v: 'premium', l: 'Prem' }, { v: 'diesel', l: 'Dsl' }] as f (f.v)}
            <button type="button" class="u-chip px-1.5" aria-pressed={trayFilter === f.v} onclick={() => (trayFilter = f.v as typeof trayFilter)}>
              {#if f.v !== 'all'}<i class="u-swatch" style="background: var(--u-prod-{f.v})"></i>{/if}{f.l}
            </button>
          {/each}
        </div>
        <div class="-mx-1 flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto px-1 py-1" data-testid="tray">
          {#if !data}
            {#each [0, 1, 2, 3] as i (i)}<div class="u-skel h-[86px]! w-full"></div>{/each}
          {:else if tray.length === 0}
            <p class="py-6 text-center text-sm text-ink-2" data-state="empty">
              {unassigned.length === 0 ? 'All reorder windows are covered. No loads to place.' : 'No unassigned loads for this product.'}
            </p>
          {:else}
            {#each tray as l (l.id)}
              <LoadCard
                load={l}
                variant="tray"
                nowMs={nowMs}
                selected={selectedId === l.id}
                lifted={drag?.load.id === l.id && drag.started}
                tabindex={0}
                role="button"
                aria-roledescription="draggable load"
                srLabel="Unassigned."
                aria-pressed={drag?.load.id === l.id && drag.mode === 'keyboard'}
                onpointerdown={(e: PointerEvent) => onCardPointerDown(e, l, 'tray')}
                onkeydown={onBoardKeydown}
                onfocus={() => select(l.id, false)}
              />
            {/each}
          {/if}
        </div>
        <p class="border-t border-dashed border-line-strong pt-2.5 text-xs text-ink-3">Drag onto a lane, or select and press Enter.</p>
      </aside>

      <!-- Board -->
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <section
        class="u-card relative flex min-w-0 flex-1 flex-col overflow-hidden"
        role="application"
        aria-label="Dispatch board"
        aria-roledescription="timeline"
        aria-busy={board.loading && !data}
        onkeydown={onBoardKeydown}
      >
        {#if board.error && data}
          <div class="p-2"><ErrorPanel compact message="Couldn't load the plan. {board.error}" onretry={() => board.load()} /></div>
        {/if}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (scrollable region must be keyboard reachable) -->
        <div bind:this={scroller} class="relative min-h-0 flex-1 overflow-auto" data-testid="board-scroll" onscroll={onScroll} tabindex="0" role="region" aria-label="Truck lanes, scroll for more hours">
          <div class="relative" style="width: {LABEL_W + trackW}px">
            <!-- axis -->
            <div class="sticky top-0 z-20 flex h-7 border-b border-line-strong bg-surface">
              <div class="sticky left-0 z-10 flex w-[168px] shrink-0 items-center border-r border-line-strong bg-surface px-3 text-xs font-semibold text-ink-2">Truck</div>
              <div class="relative" style="width: {trackW}px" aria-hidden="true">
                {#each hoursList as h (h)}
                  <span
                    class="num absolute top-1.5 h-[22px] border-l pl-1 text-[10.5px] leading-4 {h % 4 === 0 ? 'border-line-strong font-semibold text-ink' : 'border-line text-ink-3'}"
                    style="left: {h * PX_PER_HOUR}px">{hm(new Date(fromMs + h * 3600e3))}</span
                  >
                {/each}
              </div>
            </div>

            {#if !data}
              {#each [0, 1, 2, 3, 4] as i (i)}
                <div class="flex border-b border-line" style="height: {LANE_H}px" aria-hidden="true">
                  <div class="sticky left-0 flex w-[168px] shrink-0 flex-col gap-2 border-r border-line-strong bg-surface p-3"><span class="u-skel w-12"></span><span class="u-skel w-24"></span></div>
                  <div class="relative flex-1 bg-surface-2"><span class="u-skel absolute top-4 h-[72px]! w-48" style="left: {80 + i * 90}px"></span></div>
                </div>
              {/each}
            {:else if lanes.length === 0}
              <p class="p-10 text-center text-sm text-ink-2" data-state="empty">No trucks have a shift in this window. Check trucks in Setup.</p>
            {:else}
              {#each lanes as lane, li (lane.truck.id)}
                {@const shiftPct = lane.shift ? Math.min(100, (lane.used_minutes / Math.max(lane.shift.limit_minutes, 1)) * 100) : 0}
                <div class="flex border-b border-line" style="height: {LANE_H}px" role="group" aria-label="Truck {lane.truck.code}" data-lane={lane.truck.code}>
                  <div class="sticky left-0 z-10 flex w-[168px] shrink-0 flex-col gap-0.5 border-r border-line-strong bg-surface px-3 py-2">
                    <div class="flex items-baseline justify-between">
                      <b class="num text-[13px]">{lane.truck.code}</b>
                      <span class="num text-[10.5px] text-ink-3">{capacityLabel(lane)}</span>
                    </div>
                    {#if lane.shift}
                      <span class="num text-[10.5px] text-ink-2">Shift {hm(lane.shift.starts_at)}–{hm(lane.shift.ends_at)}</span>
                      <span class="truncate text-[10.5px] text-ink-3">{lane.shift.driver_name}</span>
                      <div class="mt-auto h-1 rounded-full bg-surface-3" role="img" aria-label="Shift {dur(lane.used_minutes)} of {dur(lane.shift.limit_minutes)}, {lane.shift_severity === 'green' ? 'ok' : lane.shift_severity === 'amber' ? 'near limit' : 'over limit'}">
                        <div class="h-full rounded-full" style="width: {shiftPct}%; background: {shiftColor[lane.shift_severity]}"></div>
                      </div>
                      <span class="num text-[10.5px] text-ink-2">{dur(lane.used_minutes)} of {dur(lane.shift.limit_minutes)}</span>
                    {:else}
                      <span class="text-[10.5px] text-ink-3">No shift today</span>
                    {/if}
                  </div>
                  <div
                    bind:this={tracks[li]}
                    class="u-track relative shrink-0 {drag?.started && drag.laneIdx === li ? (ghostValid ? 'u-drop' : 'u-drop-bad') : ''}"
                    style="width: {trackW}px; --hour: {PX_PER_HOUR}px"
                    data-testid="track-{lane.truck.code}"
                  >
                    {#if lane.shift}
                      <div class="u-shift absolute inset-y-0" style="left: {xOf(Date.parse(lane.shift.starts_at))}px; width: {xOf(Date.parse(lane.shift.ends_at)) - xOf(Date.parse(lane.shift.starts_at))}px"></div>
                    {/if}
                    {#each hoursList.filter((h) => h % 4 === 0 && h > 0) as h (h)}
                      <div class="absolute inset-y-0 border-l border-line" style="left: {h * PX_PER_HOUR}px" aria-hidden="true"></div>
                    {/each}
                    {#if lane.loads.length === 0 && !drag?.started}
                      <span class="pointer-events-none absolute top-1/2 -translate-y-1/2 text-xs text-ink-3" style="left: max({lane.shift ? xOf(Date.parse(lane.shift.starts_at)) + 12 : 12}px, {xOf(nowMs) + 12}px)" data-state="empty">Drop a load here</span>
                    {/if}
                    {#each lane.loads as l (l.id)}
                      {@const sev = drag?.load.id === l.id ? null : (lastEval[l.id]?.overall ?? l.check_status)}
                      <LoadCard
                        load={l}
                        variant="lane"
                        nowMs={nowMs}
                        slots={lane.truck.compartments}
                        overPositions={overOf(l.id)}
                        outline={sev}
                        selected={selectedId === l.id}
                        lifted={drag?.load.id === l.id && drag.started}
                        pending={pending.includes(l.id)}
                        style="left: {xOf(Date.parse(l.start_at ?? ''))}px; width: {laneWidthOf(l)}px; {l.status !== 'planned' ? 'cursor: pointer' : ''}"
                        tabindex={0}
                        role="button"
                        aria-roledescription="draggable load"
                        srLabel="{l.product.name}, truck {lane.truck.code}, {l.status}."
                        onpointerdown={(e: PointerEvent) => onCardPointerDown(e, l, 'lane')}
                        onfocus={() => select(l.id, false)}
                      />
                      {#if popoverFor === l.id && !drag && popoverEval(l.id)}
                        <div class="absolute z-30" style="left: {popX(xOf(Date.parse(l.start_at ?? '')), laneWidthOf(l))}px; top: {li >= lanes.length - 2 && lanes.length > 3 ? -150 : 4}px">
                          <div class="relative">
                            <EvalPanel compact title="{l.code} on {lane.truck.code} at {hm(l.start_at)}" evaluation={popoverEval(l.id)} pending={false} failed={false} evaluatedAt={evaluator.evaluatedAt} />
                            <button type="button" class="u-btn u-btn-ghost absolute right-1 top-1 h-6 w-6 px-0" aria-label="Dismiss check" onclick={() => (popoverFor = null)}>
                              <svg width="10" height="10" viewBox="0 0 14 14" aria-hidden="true"><path d="M3 3l8 8M11 3l-8 8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
                            </button>
                          </div>
                        </div>
                      {/if}
                    {/each}

                    {#if drag?.started && drag.laneIdx === li && ghostStartMs != null}
                      {@const gx = xOf(ghostStartMs)}
                      <div class="u-guide {ghostValid ? '' : 'bad'}" style="left: {gx}px" aria-hidden="true"><em class="num">{hm(new Date(ghostStartMs))}</em></div>
                      <LoadCard
                        bind:el={ghostEl}
                        load={drag.load}
                        variant="ghost"
                        nowMs={nowMs}
                        slots={lane.truck.compartments}
                        overPositions={overOf(drag.load.id)}
                        outline={ghostValid ? (ghostEval?.overall ?? null) : 'red'}
                        style="left: {gx}px; width: {Math.max(24, ghostMin * PX_PER_MIN)}px; cursor: {ghostValid ? 'grabbing' : 'not-allowed'}"
                        aria-hidden="true"
                        data-testid="ghost"
                      />
                      <div
                        class="pointer-events-none absolute z-30"
                        style="left: {popX(gx, Math.max(24, ghostMin * PX_PER_MIN))}px; top: {li >= lanes.length - 2 && lanes.length > 3 ? -150 : 4}px"
                      >
                        <EvalPanel
                          compact
                          title="{drag.load.code} on {lane.truck.code} at {hm(new Date(ghostStartMs))}"
                          evaluation={ghostEval}
                          pending={evaluator.pending}
                          failed={evaluator.failed}
                          evaluatedAt={evaluator.evaluatedAt}
                        />
                        {#if invalidReason}<p class="mt-1 rounded-sm bg-danger px-2 py-1 text-2xs font-semibold text-ink-inverse">Can't drop: {invalidReason}</p>{/if}
                      </div>
                    {/if}
                  </div>
                </div>
              {/each}
              <!-- now line -->
              {#if nowMs >= fromMs && nowMs <= toMs}
                <div class="u-now" style="left: {LABEL_W + xOf(nowMs)}px" aria-hidden="true"><em class="num">NOW {hm(new Date(nowMs))}</em></div>
              {/if}
            {/if}
          </div>
        </div>

        <footer class="flex h-[52px] shrink-0 items-center gap-6 overflow-hidden border-t border-line-strong bg-surface px-4">
          <div class="flex shrink-0 flex-col whitespace-nowrap leading-[15px]"><span class="text-[10.5px] text-ink-3">Loads placed</span><b class="num text-[13px]">{placedCount} of {placedCount + unassigned.length}</b></div>
          <div class="flex shrink-0 flex-col whitespace-nowrap leading-[15px]"><span class="text-[10.5px] text-ink-3">Gallons planned</span><b class="num text-[13px]">{gal(placedGallons)}</b></div>
          <div class="flex shrink-0 flex-col whitespace-nowrap leading-[15px]"><span class="text-[10.5px] text-ink-3">Avg landed</span><b class="num text-[13px]">{perGal(avgLanded)}</b></div>
          <div class="flex shrink-0 flex-col whitespace-nowrap leading-[15px]"><span class="text-[10.5px] text-ink-3">Failing checks</span><b class="num text-[13px] {failing ? 'text-danger-ink' : ''}">{failing}</b></div>
          <div class="flex-1"></div>
          <p class="min-w-0 items-center gap-x-1 whitespace-nowrap text-[11px] text-ink-2 {whyId == null ? 'flex' : 'hidden 2xl:flex'}">
            Keyboard: <Kbd>Enter</Kbd> pick up <Kbd>←→</Kbd> 15 min <Kbd>↑↓</Kbd> lane <Kbd>Esc</Kbd> cancel <Kbd>Del</Kbd> unassign <Kbd>w</Kbd> why
          </p>
        </footer>
      </section>

      {#if whyId != null}
        <WhyPanel loadId={whyId} liveEval={lastEval[whyId] ?? null} version={whyVersion} onclose={() => (whyId = null)} />
      {/if}
    </div>
  {/if}
</div>

<!-- floating ghost when the pointer is outside any lane -->
{#if drag?.started && drag.mode === 'pointer' && drag.laneIdx == null}
  <div class="pointer-events-none fixed z-50 w-[240px]" style="left: {drag.pointerX - drag.grabX}px; top: {drag.pointerY - 20}px; opacity: .8" aria-hidden="true">
    <LoadCard load={drag.load} variant="tray" nowMs={nowMs} class="shadow-[var(--shadow-3)]" />
  </div>
{/if}

<div class="sr-only" aria-live="polite" data-testid="live">{liveText}</div>

<style>
  .u-track {
    background-color: var(--u-surface-2);
    background-image: repeating-linear-gradient(90deg, var(--u-grid) 0 1px, transparent 1px var(--hour));
  }
  .u-shift {
    background-color: var(--u-surface);
    background-image: repeating-linear-gradient(90deg, var(--u-grid) 0 1px, transparent 1px var(--hour));
    background-position: inherit;
  }
  .u-drop { outline: 2px solid var(--u-accent); outline-offset: -2px; }
  .u-drop::after { content: ''; position: absolute; inset: 0; background: var(--u-ghost); pointer-events: none; }
  .u-drop-bad { outline: 2px solid var(--u-danger); outline-offset: -2px; cursor: not-allowed; }
  .u-guide { position: absolute; top: 0; bottom: 0; border-left: 2px dashed var(--u-accent); z-index: 7; }
  .u-guide.bad { border-color: var(--u-danger); }
  .u-guide em { position: absolute; top: -1px; left: 3px; font-size: 10px; font-weight: 600; font-style: normal; background: var(--u-accent); color: var(--u-ink-inverse); padding: 0 4px; border-radius: 2px; line-height: 14px; }
  .u-guide.bad em { background: var(--u-danger); }
  .u-now { position: absolute; top: 28px; bottom: 0; border-left: 2px solid var(--u-accent); z-index: 15; pointer-events: none; }
  .u-now em { position: absolute; top: 0; left: -1px; background: var(--u-accent); color: var(--u-ink-inverse); font-size: 9.5px; font-weight: 600; padding: 0 4px; line-height: 14px; font-style: normal; white-space: nowrap; border-radius: 0 0 3px 0; }
</style>
