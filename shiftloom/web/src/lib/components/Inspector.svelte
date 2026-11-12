<script lang="ts">
  import { ws } from '../workspace.svelte';
  import { DAYS, DAYS_LONG, SLOT, type Day } from '../engine/types';
  import { dateLabel, fmt, fmtHours } from '../engine/time';
  import { RULE_LABELS } from '../engine/rules';

  const s = $derived(ws.selected);
  const emp = $derived(s ? ws.doc.employees.find((e) => e.id === s.employeeId) : undefined);
  const role = $derived(s ? ws.doc.roles.find((r) => r.id === s.roleId) : undefined);
  const issues = $derived(s ? ws.violations.filter((v) => v.shiftIds.includes(s.id)) : []);
  const times = $derived.by(() => {
    const out: number[] = [];
    for (let t = ws.doc.location.open; t <= ws.doc.location.close; t += SLOT) out.push(t);
    return out;
  });
  const dayGaps = $derived(ws.gaps.filter((g) => g.day === ws.day));
  const dayIssues = $derived(ws.violations.filter((v) => v.day === ws.day && v.severity !== 'info'));
  const dayShifts = $derived(ws.doc.shifts.filter((x) => x.day === ws.day));
  const dayHours = $derived(dayShifts.reduce((a, x) => a + (x.end - x.start) / 60, 0));
  const dayCost = $derived(dayShifts.reduce((a, x) => a + ((x.end - x.start) / 60) * (ws.doc.employees.find((e) => e.id === x.employeeId)?.rate ?? 0), 0));
  const roleName = (id: string) => ws.doc.roles.find((r) => r.id === id)?.name ?? id;
  const sevClass = { error: 'bg-short', warn: 'bg-warn', info: 'bg-faint' } as const;
</script>

<aside class="panel flex flex-col overflow-hidden" aria-label="Details">
  {#if s && emp}
    <div class="role-{role?.color} border-b border-line p-4" style="background: color-mix(in oklab, var(--role) 10%, var(--surface))">
      <div class="eyebrow" style="color: var(--role)">{role?.name} shift</div>
      <h3 class="mt-0.5 text-[18px] font-bold">{emp.name}</h3>
      <div class="num mt-1 text-[13px] text-muted">{DAYS[s.day]} {dateLabel(ws.doc.weekStart, s.day)} · {fmt(s.start)}–{fmt(s.end)} · {fmtHours((s.end - s.start) / 60)} · ${(((s.end - s.start) / 60) * emp.rate).toFixed(0)}</div>
    </div>
    <div class="flex flex-col gap-3 p-4">
      <div class="grid grid-cols-2 gap-3">
        <label class="field col-span-2">
          <span class="label">Person</span>
          <select id="insp-emp" class="input" value={s.employeeId} onchange={(e) => ws.updateShift(s.id, { employeeId: e.currentTarget.value })}>
            {#each ws.doc.employees as e (e.id)}
              <option value={e.id}>{e.name}{e.availability[s.day] ? '' : ' (unavailable)'}{e.roles.includes(s.roleId) ? '' : ' (not trained)'}</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span class="label">Role</span>
          <select id="insp-role" class="input" value={s.roleId} onchange={(e) => ws.updateShift(s.id, { roleId: e.currentTarget.value })}>
            {#each ws.doc.roles as r (r.id)}<option value={r.id}>{r.name}{emp.roles.includes(r.id) ? '' : ' (not trained)'}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span class="label">Day</span>
          <select id="insp-day" class="input" value={s.day} onchange={(e) => ws.updateShift(s.id, { day: Number(e.currentTarget.value) as Day })}>
            {#each DAYS_LONG as d, i (d)}<option value={i}>{d}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span class="label">Starts</span>
          <select id="insp-start" class="input num" value={s.start} onchange={(e) => ws.updateShift(s.id, { start: Number(e.currentTarget.value) })}>
            {#each times.filter((t) => t < s.end) as t (t)}<option value={t}>{fmt(t)}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span class="label">Ends</span>
          <select id="insp-end" class="input num" value={s.end} onchange={(e) => ws.updateShift(s.id, { end: Number(e.currentTarget.value) })}>
            {#each times.filter((t) => t > s.start) as t (t)}<option value={t}>{fmt(t)}</option>{/each}
          </select>
        </label>
      </div>

      {#if issues.length}
        <ul class="flex flex-col gap-1.5" aria-label="Rule checks for this shift">
          {#each issues as v, i (i)}
            <li class="flex gap-2 rounded-lg bg-sunk px-3 py-2 text-[12.5px]">
              <span class="mt-1.5 size-2 shrink-0 rounded-full {sevClass[v.severity]}"></span>
              <span><span class="font-semibold">{RULE_LABELS[v.rule]}.</span> {v.message}</span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="flex items-center gap-2 rounded-lg bg-ok-soft px-3 py-2 text-[12.5px]"><span class="size-2 rounded-full bg-ok"></span>Passes every rule check.</p>
      {/if}

      {#if s.reason}
        <div class="rounded-lg border border-dashed border-line p-3">
          <div class="eyebrow mb-1">Why this shift</div>
          <p class="text-[12.5px] leading-relaxed text-muted">{s.reason}</p>
        </div>
      {/if}

      <div class="flex flex-wrap gap-2">
        <button class="btn btn-sm" onclick={() => ws.updateShift(s.id, { pinned: !s.pinned })}>{s.pinned ? 'Unpin' : 'Pin'} <kbd>P</kbd></button>
        <button
          class="btn btn-sm"
          onclick={() => ws.addShift({ employeeId: s.employeeId, roleId: s.roleId, day: ((s.day + 1) % 7) as Day, start: s.start, end: s.end })}
        >Copy to {DAYS[(s.day + 1) % 7]}</button>
        <button class="btn btn-sm ml-auto text-short" onclick={() => ws.deleteShift(s.id)}>Delete</button>
      </div>
      <p class="hint">Arrow keys nudge by 30 min; Shift+arrows resize; ↑↓ hand it to someone else.</p>
    </div>
  {:else}
    <div class="border-b border-line p-4">
      <div class="eyebrow">Day summary</div>
      <h3 class="mt-0.5 text-[18px] font-bold">{DAYS_LONG[ws.day]}</h3>
      <dl class="mt-3 grid grid-cols-3 gap-2 text-center">
        <div class="rounded-lg bg-sunk py-2"><dt class="text-[11px] text-muted">Shifts</dt><dd class="num text-[16px] font-semibold">{dayShifts.length}</dd></div>
        <div class="rounded-lg bg-sunk py-2"><dt class="text-[11px] text-muted">Hours</dt><dd class="num text-[16px] font-semibold">{dayHours.toFixed(1)}</dd></div>
        <div class="rounded-lg bg-sunk py-2"><dt class="text-[11px] text-muted">Wages</dt><dd class="num text-[16px] font-semibold">${Math.round(dayCost)}</dd></div>
      </dl>
    </div>
    <div class="flex flex-col gap-4 overflow-y-auto p-4">
      <section>
        <h4 class="eyebrow mb-2">Under-staffed windows</h4>
        {#if dayGaps.length}
          <ul class="flex flex-col gap-1.5">
            {#each dayGaps as g (g.roleId + g.start)}
              <li class="flex items-center gap-2 rounded-lg border border-line px-3 py-2">
                <span class="role-{ws.doc.roles.find((r) => r.id === g.roleId)?.color} size-2 rounded-full bg-[var(--role)]"></span>
                <span class="min-w-0 flex-1 text-[12.5px]"><span class="font-semibold">{roleName(g.roleId)}</span> <span class="num text-muted">{fmt(g.start)}–{fmt(g.end)}</span>{#if g.short > 1}<span class="text-short"> · short {g.short}</span>{/if}</span>
                <button class="btn btn-sm" onclick={() => ws.fillGap(g.day, g.roleId, g.start, g.end)}>Fill</button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="text-[12.5px] text-muted">Every half-hour meets the forecast.</p>
        {/if}
      </section>
      <section>
        <h4 class="eyebrow mb-2">Rule checks</h4>
        {#if dayIssues.length}
          <ul class="flex flex-col gap-1.5">
            {#each dayIssues as v, i (i)}
              <li>
                <button class="flex w-full gap-2 rounded-lg bg-sunk px-3 py-2 text-left text-[12.5px] hover:bg-line/60" onclick={() => (ws.selectedId = v.shiftIds[v.shiftIds.length - 1])}>
                  <span class="mt-1.5 size-2 shrink-0 rounded-full {sevClass[v.severity]}"></span>
                  <span>{v.message}</span>
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="text-[12.5px] text-muted">No problems on this day.</p>
        {/if}
      </section>
      <p class="hint">Select a shift to edit it. Drag across an empty row to draw one; click a red coverage cell to fill that window.</p>
    </div>
  {/if}
</aside>
