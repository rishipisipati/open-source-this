<script lang="ts">
  import { ws } from '../workspace.svelte';
  import { DAYS_LONG, SLOT, type Shift } from '../engine/types';
  import { dateLabel, fmt, fmtHours, snap } from '../engine/time';
  import { weeklyHours } from '../engine/rules';

  const LABEL_W = 196;
  const ROW_H = 44;
  const MIN_TL = 860;

  let outerW = $state(1100);
  const open = $derived(ws.doc.location.open);
  const close = $derived(ws.doc.location.close);
  const span = $derived(close - open);
  const tlW = $derived(Math.max(MIN_TL, outerW - LABEL_W - 2));
  const ppm = $derived(tlW / span);
  const x = (m: number) => (m - open) * ppm;
  const hoursTicks = $derived(Array.from({ length: Math.floor(span / 60) + 1 }, (_, i) => open + i * 60));

  const day = $derived(ws.day);
  const employees = $derived(ws.doc.employees);
  const roles = $derived(ws.doc.roles);
  const roleOf = (id: string) => roles.find((r) => r.id === id);

  // --- interaction state -------------------------------------------------
  type Drag =
    | { kind: 'move' | 'start' | 'end'; id: string; x0: number; y0: number; orig: Shift; start: number; end: number; row: number; moved: boolean }
    | { kind: 'draw'; row: number; anchor: number; cur: number; moved: boolean };
  let drag = $state<Drag | null>(null);
  let tlEl: HTMLDivElement | undefined = $state();

  const dayShifts = $derived(ws.doc.shifts.filter((s) => s.day === day));
  const issuesByShift = $derived.by(() => {
    const m = new Map<string, 'error' | 'warn' | 'info'>();
    const rank = { error: 3, warn: 2, info: 1 };
    for (const v of ws.violations)
      for (const id of v.shiftIds) if (!m.has(id) || rank[v.severity] > rank[m.get(id)!]) m.set(id, v.severity);
    return m;
  });

  function minuteAt(clientX: number) {
    const r = tlEl!.getBoundingClientRect();
    return open + (clientX - r.left) / ppm;
  }

  function startShiftDrag(e: PointerEvent, s: Shift, kind: 'move' | 'start' | 'end') {
    if (e.button !== 0) return;
    e.stopPropagation();
    ws.selectedId = s.id;
    const row = employees.findIndex((x) => x.id === s.employeeId);
    drag = { kind, id: s.id, x0: e.clientX, y0: e.clientY, orig: { ...s }, start: s.start, end: s.end, row, moved: false };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function startDraw(e: PointerEvent, row: number) {
    if (e.button !== 0) return;
    const m = Math.floor(minuteAt(e.clientX) / SLOT) * SLOT;
    drag = { kind: 'draw', row, anchor: m, cur: m, moved: false };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function onMove(e: PointerEvent) {
    if (!drag) return;
    if (drag.kind === 'draw') {
      const m = Math.floor(minuteAt(e.clientX) / SLOT) * SLOT;
      drag.cur = Math.max(open, Math.min(close - SLOT, m));
      drag.moved = drag.moved || drag.cur !== drag.anchor;
      return;
    }
    const dm = snap((e.clientX - drag.x0) / ppm);
    const len = drag.orig.end - drag.orig.start;
    if (Math.abs(e.clientX - drag.x0) > 3 || Math.abs(e.clientY - drag.y0) > 3) drag.moved = true;
    if (drag.kind === 'move') {
      const st = Math.max(open, Math.min(close - len, drag.orig.start + dm));
      drag.start = st;
      drag.end = st + len;
      const empId = drag.orig.employeeId;
      const origRow = employees.findIndex((x) => x.id === empId);
      drag.row = Math.max(0, Math.min(employees.length - 1, origRow + Math.round((e.clientY - drag.y0) / ROW_H)));
    } else if (drag.kind === 'start') {
      drag.start = Math.max(open, Math.min(drag.orig.end - SLOT, drag.orig.start + dm));
    } else {
      drag.end = Math.min(close, Math.max(drag.orig.start + SLOT, drag.orig.end + dm));
    }
  }

  function onUp() {
    window.removeEventListener('pointermove', onMove);
    const d = drag;
    drag = null;
    if (!d) return;
    if (d.kind === 'draw') {
      if (!d.moved) {
        ws.selectedId = null;
        return;
      }
      const emp = employees[d.row];
      const start = Math.min(d.anchor, d.cur);
      const end = Math.max(d.anchor, d.cur) + SLOT;
      const roleId = emp.roles.includes(ws.drawRole) ? ws.drawRole : emp.roles[0];
      ws.addShift({ employeeId: emp.id, roleId, day, start, end });
      return;
    }
    if (!d.moved) return;
    const employeeId = employees[d.row].id;
    if (d.start !== d.orig.start || d.end !== d.orig.end || employeeId !== d.orig.employeeId) {
      ws.updateShift(d.id, { start: d.start, end: d.end, employeeId });
    }
  }

  function dblCreate(e: MouseEvent, row: number) {
    const emp = employees[row];
    const m = Math.floor(minuteAt(e.clientX) / SLOT) * SLOT;
    const start = Math.max(open, Math.min(close - 240, m));
    const roleId = emp.roles.includes(ws.drawRole) ? ws.drawRole : emp.roles[0];
    ws.addShift({ employeeId: emp.id, roleId, day, start, end: start + 240 });
  }

  /** What to render for a shift, including live drag preview. */
  function view(s: Shift) {
    if (drag && drag.kind !== 'draw' && drag.id === s.id) return { start: drag.start, end: drag.end, row: drag.row };
    return { start: s.start, end: s.end, row: employees.findIndex((e) => e.id === s.employeeId) };
  }

  // --- demand sparkline ---------------------------------------------------
  const DEM_H = 56;
  const fc = $derived(ws.forecast[day]);
  const peak = $derived(Math.max(...ws.forecast.flat().map((f) => f.hi)));
  const y = (v: number) => DEM_H - 4 - (v / peak) * (DEM_H - 10);
  const linePath = $derived(fc.map((f, i) => `${i ? 'L' : 'M'}${x(open + i * SLOT + SLOT / 2).toFixed(1)},${y(f.mean).toFixed(1)}`).join(''));
  const bandPath = $derived(
    fc.map((f, i) => `${i ? 'L' : 'M'}${x(open + i * SLOT + SLOT / 2).toFixed(1)},${y(f.hi).toFixed(1)}`).join('') +
      [...fc].reverse().map((f, i) => `L${x(open + (fc.length - 1 - i) * SLOT + SLOT / 2).toFixed(1)},${y(f.lo).toFixed(1)}`).join('') + 'Z'
  );
  const events = $derived(ws.doc.events.filter((e) => e.day === day));

  function gapAt(ri: number, s: number) {
    const t = open + s * SLOT;
    return ws.gaps.find((g) => g.day === day && g.roleId === roles[ri].id && g.start <= t && g.end > t);
  }
</script>

<section class="panel overflow-hidden" aria-label="Day board">
  <div class="flex flex-wrap items-center gap-3 border-b border-line px-4 py-3">
    <div class="flex items-center gap-1">
      <button class="btn btn-ghost btn-sm" aria-label="Previous day" onclick={() => (ws.day = ((ws.day + 6) % 7) as typeof ws.day)}>‹</button>
      <h2 class="min-w-[170px] text-[18px] font-bold">{DAYS_LONG[day]} <span class="font-normal text-muted">{dateLabel(ws.doc.weekStart, day)}</span></h2>
      <button class="btn btn-ghost btn-sm" aria-label="Next day" onclick={() => (ws.day = ((ws.day + 1) % 7) as typeof ws.day)}>›</button>
    </div>
    <div class="flex items-center gap-2" role="radiogroup" aria-label="Role for new shifts">
      <span class="text-[12px] font-semibold text-muted">Draw as</span>
      {#each roles as r (r.id)}
        <button
          role="radio"
          aria-checked={ws.drawRole === r.id}
          class="role-{r.color} inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[12px] font-semibold transition-colors {ws.drawRole === r.id ? 'border-[var(--role)] bg-[color-mix(in_oklab,var(--role)_14%,var(--surface))]' : 'border-line text-muted hover:text-ink'}"
          onclick={() => (ws.drawRole = r.id)}
        ><span class="size-2 rounded-full bg-[var(--role)]"></span>{r.name}</button>
      {/each}
    </div>
    <div class="ml-auto flex items-center gap-2">
      <button class="btn btn-sm" onclick={() => ws.runAuto({ days: [day], keepAll: true }, `Fill gaps ${DAYS_LONG[day]}`)} title="Add shifts for under-staffed windows, keeping existing ones (F)">Fill gaps</button>
      <button class="btn btn-sm" onclick={() => ws.runAuto({ days: [day] }, `Rebuild ${DAYS_LONG[day]}`)} title="Rebuild this day's unpinned shifts">Rebuild day</button>
    </div>
  </div>

  <div class="overflow-x-auto" bind:clientWidth={outerW}>
    <div class="relative select-none" style="width:{LABEL_W + tlW}px; --hour:{60 * ppm}px">
      <!-- time axis -->
      <div class="flex h-7 border-b border-line text-[11px] text-faint">
        <div class="sticky left-0 z-10 shrink-0 border-r border-line bg-surface" style="width:{LABEL_W}px"></div>
        <div class="relative" style="width:{tlW}px">
          {#each hoursTicks as t (t)}
            <span class="num absolute top-1.5 -translate-x-1/2" style="left:{x(t)}px">{t === open || t === close ? '' : fmt(t)}</span>
          {/each}
        </div>
      </div>

      <!-- demand -->
      <div class="flex border-b border-line">
        <div class="sticky left-0 z-10 flex shrink-0 flex-col justify-center border-r border-line bg-surface px-4" style="width:{LABEL_W}px">
          <span class="eyebrow">Demand</span>
          <span class="text-[11px] text-muted">transactions / 30 min</span>
        </div>
        <svg width={tlW} height={DEM_H} class="block" aria-label="Forecast demand for {DAYS_LONG[day]}" role="img">
          {#each events as ev (ev.id)}
            <rect x={x(ev.start)} y="0" width={x(ev.end) - x(ev.start)} height={DEM_H} fill="var(--accent-soft)" />
            <text x={x(ev.start) + 6} y="13" font-size="10.5" font-weight="600" fill="var(--accent)">{ev.label} +{ev.liftPct}%</text>
          {/each}
          <path d={bandPath} fill="var(--faint)" opacity=".18" />
          <path d={linePath} fill="none" stroke="var(--ink)" stroke-width="1.6" stroke-linejoin="round" />
        </svg>
      </div>

      <!-- coverage per role -->
      {#each roles as r, ri (r.id)}
        <div class="flex border-b border-line">
          <div class="role-{r.color} sticky left-0 z-10 flex shrink-0 items-center gap-2 border-r border-line bg-surface px-4" style="width:{LABEL_W}px">
            <span class="size-2 rounded-full bg-[var(--role)]"></span>
            <span class="text-[12px] font-semibold">{r.name}</span>
            <span class="ml-auto text-[11px] text-faint">have − need</span>
          </div>
          <div class="flex h-7" style="width:{tlW}px">
            {#each ws.required[day][ri] as need, s (s)}
              {@const have = ws.cov[day][ri][s]}
              {@const delta = have - need}
              {@const g = delta < 0 ? gapAt(ri, s) : undefined}
              <button
                class="cov num {delta < 0 ? 'short' : delta > 0 ? 'over' : 'ok'}"
                style="width:{SLOT * ppm}px"
                title="{fmt(open + s * SLOT)}: need {need}, have {have}{delta < 0 ? ' · click to fill this gap' : ''}"
                disabled={delta >= 0}
                onclick={() => g && ws.fillGap(day, r.id, g.start, g.end)}
              >{delta === 0 ? '' : delta > 0 ? `+${delta}` : delta}</button>
            {/each}
          </div>
        </div>
      {/each}

      <!-- people -->
      {#each employees as emp, row (emp.id)}
        {@const a = emp.availability[day]}
        {@const wk = weeklyHours(ws.doc.shifts, emp.id)}
        <div class="flex border-b border-line last:border-b-0" style="height:{ROW_H}px">
          <div class="sticky left-0 z-10 flex shrink-0 flex-col justify-center gap-1 border-r border-line bg-surface px-4" style="width:{LABEL_W}px">
            <div class="flex items-center gap-1.5">
              <span class="truncate text-[13px] font-semibold {a ? '' : 'text-faint'}">{emp.name}</span>
              <span class="ml-auto flex gap-0.5">
                {#each emp.roles as rid (rid)}<span class="role-{roleOf(rid)?.color} size-1.5 rounded-full bg-[var(--role)]" title={roleOf(rid)?.name}></span>{/each}
              </span>
            </div>
            <div class="flex items-center gap-1.5" title="{fmtHours(wk)} scheduled this week · target {emp.targetHours}h · max {emp.maxHours}h">
              <div class="relative h-1 flex-1 overflow-hidden rounded-full bg-sunk">
                <div class="h-full rounded-full {wk > emp.maxHours ? 'bg-short' : wk >= emp.targetHours ? 'bg-ok' : 'bg-faint'}" style="width:{Math.min(100, (wk / emp.maxHours) * 100)}%"></div>
                <div class="absolute top-0 h-full w-px bg-ink/50" style="left:{(emp.targetHours / emp.maxHours) * 100}%"></div>
              </div>
              <span class="num text-[10.5px] text-muted">{wk.toFixed(wk % 1 ? 1 : 0)}/{emp.maxHours}h</span>
            </div>
          </div>
          <div
            bind:this={tlEl}
            class="lane relative"
            style="width:{tlW}px"
            role="presentation"
            onpointerdown={(e) => startDraw(e, row)}
            ondblclick={(e) => dblCreate(e, row)}
          >
            {#if !a}
              <div class="hatch absolute inset-0"><span class="absolute left-3 top-1/2 -translate-y-1/2 text-[11px] text-faint">Unavailable</span></div>
            {:else}
              {#if a.start > open}<div class="hatch absolute inset-y-0 left-0" style="width:{x(Math.min(close, a.start))}px"></div>{/if}
              {#if a.end < close}<div class="hatch absolute inset-y-0 right-0" style="left:{x(Math.max(open, a.end))}px"></div>{/if}
            {/if}
          </div>
        </div>
      {/each}

      <!-- shift layer, positioned over the lanes -->
      <div class="pointer-events-none absolute" style="left:{LABEL_W}px; top:{28 + DEM_H + 1 + roles.length * 29}px; width:{tlW}px">
        {#each dayShifts as s (s.id)}
          {@const v = view(s)}
          {@const role = roleOf(s.roleId)}
          {@const sev = issuesByShift.get(s.id)}
          {@const sel = ws.selectedId === s.id}
          <div
            class="shift role-{role?.color ?? 'bar'} pointer-events-auto absolute {sel ? 'sel' : ''} {sev === 'error' ? 'bad' : ''} {drag && drag.kind !== 'draw' && drag.id === s.id ? 'dragging' : ''}"
            style="left:{x(v.start)}px; width:{Math.max(8, (v.end - v.start) * ppm)}px; top:{v.row * ROW_H + 5}px; height:{ROW_H - 10}px"
            role="button"
            tabindex="0"
            aria-label="{employees[v.row]?.name}, {role?.name}, {fmt(v.start)} to {fmt(v.end)}"
            aria-pressed={sel}
            onpointerdown={(e) => startShiftDrag(e, s, 'move')}
            onkeydown={(e) => e.key === 'Enter' && (ws.selectedId = s.id)}
            onfocus={() => (ws.selectedId = s.id)}
          >
            <span class="handle left-0" role="presentation" onpointerdown={(e) => startShiftDrag(e, s, 'start')}></span>
            <span class="flex min-w-0 items-center gap-1.5 overflow-hidden px-2.5">
              {#if s.pinned}<svg width="10" height="10" viewBox="0 0 16 16" class="shrink-0" aria-label="Pinned"><path d="M9.5 1l5.5 5.5-2 .5-3 3 .5 4-1.5 1L6 12l-4 4-1-1 4-4-3-3 1-1.5 4 .5 3-3z" fill="currentColor" /></svg>{/if}
              <span class="num truncate text-[11.5px] font-semibold">{fmt(v.start)}–{fmt(v.end)}</span>
              <span class="truncate text-[11px] opacity-70">{role?.name} · {fmtHours((v.end - v.start) / 60)}</span>
            </span>
            {#if sev === 'error' || sev === 'warn'}<span class="dot {sev}" aria-hidden="true"></span>{/if}
            <span class="handle right-0" role="presentation" onpointerdown={(e) => startShiftDrag(e, s, 'end')}></span>
          </div>
        {/each}
        {#if drag && drag.kind === 'draw' && drag.moved}
          {@const st = Math.min(drag.anchor, drag.cur)}
          {@const en = Math.max(drag.anchor, drag.cur) + SLOT}
          <div class="shift ghost absolute" style="left:{x(st)}px; width:{(en - st) * ppm}px; top:{drag.row * ROW_H + 5}px; height:{ROW_H - 10}px">
            <span class="num px-2.5 text-[11.5px] font-semibold">{fmt(st)}–{fmt(en)} · {fmtHours((en - st) / 60)}</span>
          </div>
        {/if}
      </div>
    </div>
  </div>
</section>

<style>
  .lane {
    background-image: repeating-linear-gradient(90deg, var(--line) 0 1px, transparent 1px var(--hour));
    cursor: crosshair;
  }
  .hatch {
    background: repeating-linear-gradient(135deg, var(--hatch) 0 6px, transparent 6px 12px), color-mix(in oklab, var(--sunk) 55%, transparent);
    pointer-events: none;
  }
  .cov { height: 100%; border-right: 1px solid var(--surface); font-size: 10.5px; font-weight: 600; display: grid; place-items: center; }
  .cov.ok { background: var(--ok-soft); }
  .cov.over { background: var(--over-soft); color: var(--over); }
  .cov.short { background: var(--short-soft); color: var(--short); cursor: pointer; box-shadow: inset 0 -2px 0 var(--short); }
  .cov.short:hover { background: color-mix(in oklab, var(--short) 30%, var(--surface)); }
  .shift {
    display: flex; align-items: center; border-radius: 8px; cursor: grab; color: var(--ink);
    background: color-mix(in oklab, var(--role) 20%, var(--surface));
    border: 1px solid color-mix(in oklab, var(--role) 55%, transparent);
    border-left: 4px solid var(--role);
    transition: box-shadow .15s, transform .1s;
    touch-action: none;
  }
  .shift:hover { box-shadow: var(--shadow); }
  .shift.sel { box-shadow: 0 0 0 2px var(--accent), var(--shadow); z-index: 2; }
  .shift.bad { border-color: var(--short); background-image: repeating-linear-gradient(135deg, color-mix(in oklab, var(--short) 14%, transparent) 0 5px, transparent 5px 10px); }
  .shift.dragging { cursor: grabbing; opacity: .92; z-index: 3; box-shadow: 0 8px 24px -6px rgba(0,0,0,.35); }
  .shift.ghost { border: 1.5px dashed var(--accent); background: var(--accent-soft); color: var(--accent); --role: var(--accent); }
  .handle { position: absolute; top: 0; bottom: 0; width: 8px; cursor: ew-resize; z-index: 1; }
  .dot { position: absolute; top: -4px; right: -4px; width: 10px; height: 10px; border-radius: 99px; border: 2px solid var(--surface); }
  .dot.error { background: var(--short); }
  .dot.warn { background: var(--warn); }
</style>
