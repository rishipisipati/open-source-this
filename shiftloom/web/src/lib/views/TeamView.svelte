<script lang="ts">
  import { ws } from '../workspace.svelte';
  import { DAYS, SLOT, type Employee, type Range } from '../engine/types';
  import { fmt, fmtHours, uid } from '../engine/time';
  import { weeklyHours } from '../engine/rules';

  let selId = $state<string>(ws.doc.employees[0]?.id ?? '');
  const emp = $derived(ws.doc.employees.find((e) => e.id === selId));
  const idx = $derived(ws.doc.employees.findIndex((e) => e.id === selId));
  const open = $derived(ws.doc.location.open);
  const close = $derived(ws.doc.location.close);
  const slots = $derived(Math.round((close - open) / SLOT));
  const roleOf = (id: string) => ws.doc.roles.find((r) => r.id === id);

  const errors = $derived(
    emp
      ? {
          name: emp.name.trim() ? '' : 'Name is required.',
          roles: emp.roles.length ? '' : 'Pick at least one role this person is trained for.',
          rate: emp.rate > 0 ? '' : 'Hourly rate must be more than $0.',
          hours: emp.targetHours <= emp.maxHours ? '' : `Target (${emp.targetHours}h) can't exceed the max (${emp.maxHours}h).`
        }
      : { name: '', roles: '', rate: '', hours: '' }
  );

  function set<K extends keyof Employee>(k: K, v: Employee[K]) {
    const i = idx;
    ws.edit((d) => (d.employees[i][k] = v), `${selId}-${k}`);
  }

  // availability painter: a day's availability is one contiguous window
  let paint = $state<{ day: number; from: number; to: number; mode: 'on' | 'off' } | null>(null);
  function cellOn(a: Range | null, s: number) {
    const t = open + s * SLOT;
    return !!a && t >= a.start && t < a.end;
  }
  function down(day: number, s: number) {
    if (!emp) return;
    paint = { day, from: s, to: s, mode: cellOn(emp.availability[day], s) ? 'off' : 'on' };
    window.addEventListener('pointerup', up, { once: true });
  }
  function enter(day: number, s: number) {
    if (paint && paint.day === day) paint.to = s;
  }
  function up() {
    const p = paint;
    paint = null;
    if (!p || !emp) return;
    const lo = Math.min(p.from, p.to);
    const hi = Math.max(p.from, p.to) + 1;
    const cur = emp.availability[p.day];
    let next: Range | null;
    if (p.mode === 'on') {
      const st = open + lo * SLOT;
      const en = open + hi * SLOT;
      next = cur ? { start: Math.min(cur.start, st), end: Math.max(cur.end, en) } : { start: st, end: en };
    } else {
      if (!cur) return;
      const st = open + lo * SLOT;
      const en = open + hi * SLOT;
      // trim from whichever side the erased span touches; erase in the middle keeps the larger part
      if (st <= cur.start) next = en >= cur.end ? null : { start: en, end: cur.end };
      else if (en >= cur.end) next = { start: cur.start, end: st };
      else next = st - cur.start >= cur.end - en ? { start: cur.start, end: st } : { start: en, end: cur.end };
    }
    const i = idx;
    ws.edit((d) => (d.employees[i].availability[p.day] = next));
  }
  function preview(day: number, s: number) {
    if (!emp) return false;
    const on = cellOn(emp.availability[day], s);
    if (paint && paint.day === day && s >= Math.min(paint.from, paint.to) && s <= Math.max(paint.from, paint.to)) return paint.mode === 'on';
    return on;
  }
  const presets: { label: string; r: Range | null }[] = $derived([
    { label: 'Open–close', r: { start: open, end: close } },
    { label: 'Mornings', r: { start: open, end: 14 * 60 } },
    { label: 'Evenings', r: { start: 14 * 60, end: close } },
    { label: 'Off', r: null }
  ]);

  function addPerson() {
    const id = uid();
    ws.edit((d) =>
      d.employees.push({ id, name: 'New teammate', roles: ['counter'], rate: 18, maxHours: 24, targetHours: 16, availability: [0, 1, 2, 3, 4, 5, 6].map(() => ({ start: open, end: close })) })
    );
    selId = id;
    queueMicrotask(() => (document.getElementById('emp-name') as HTMLInputElement | null)?.select());
  }
  function removePerson() {
    if (!emp) return;
    const id = emp.id;
    const name = emp.name;
    ws.edit((d) => {
      d.employees = d.employees.filter((e) => e.id !== id);
      d.shifts = d.shifts.filter((s) => s.employeeId !== id);
    });
    selId = ws.doc.employees[0]?.id ?? '';
    ws.say(`Removed ${name} and their shifts`, 'ok', true);
  }
</script>

<div class="grid items-start gap-4 lg:grid-cols-[320px_minmax(0,1fr)]">
  <section class="panel overflow-hidden" aria-label="Team">
    <div class="flex items-center justify-between border-b border-line px-4 py-3">
      <h2 class="text-[16px] font-bold">Team <span class="num font-normal text-muted">{ws.doc.employees.length}</span></h2>
      <button class="btn btn-sm" onclick={addPerson}>Add person</button>
    </div>
    <ul class="max-h-[70vh] overflow-y-auto">
      {#each ws.doc.employees as e (e.id)}
        {@const h = weeklyHours(ws.doc.shifts, e.id)}
        <li>
          <button class="flex w-full flex-col gap-1.5 border-b border-line px-4 py-2.5 text-left last:border-0 {selId === e.id ? 'bg-accent-soft' : 'hover:bg-sunk'}" onclick={() => (selId = e.id)}>
            <span class="flex items-center gap-2">
              <span class="text-[13px] font-semibold">{e.name}</span>
              <span class="ml-auto num text-[11px] text-muted">${e.rate.toFixed(2)}/h</span>
            </span>
            <span class="flex items-center gap-2">
              {#each e.roles as rid (rid)}<span class="role-{roleOf(rid)?.color} rounded-full px-1.5 text-[10.5px] font-semibold" style="background: color-mix(in oklab, var(--role) 18%, transparent)">{roleOf(rid)?.name}</span>{/each}
              <span class="ml-auto num text-[11px] {h > e.maxHours ? 'text-short' : 'text-muted'}">{fmtHours(h)} / {e.targetHours}h</span>
            </span>
          </button>
        </li>
      {/each}
    </ul>
  </section>

  {#if emp}
    <section class="panel p-4" aria-label="Edit {emp.name}">
      <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <label class="field sm:col-span-2">
          <span class="label">Name</span>
          <input id="emp-name" class="input" value={emp.name} aria-invalid={!!errors.name} oninput={(e) => set('name', e.currentTarget.value)} />
          {#if errors.name}<span class="err">{errors.name}</span>{/if}
        </label>
        <label class="field">
          <span class="label">Hourly rate ($)</span>
          <input id="emp-rate" class="input num" type="number" step="0.25" min="0" value={emp.rate} aria-invalid={!!errors.rate} oninput={(e) => set('rate', Number(e.currentTarget.value))} />
          {#if errors.rate}<span class="err">{errors.rate}</span>{/if}
        </label>
        <div class="field">
          <span class="label">Roles trained</span>
          <div class="flex flex-wrap gap-1.5 pt-1">
            {#each ws.doc.roles as r (r.id)}
              {@const on = emp.roles.includes(r.id)}
              <button
                class="role-{r.color} rounded-full border px-2.5 py-1 text-[12px] font-semibold {on ? 'border-[var(--role)]' : 'border-line text-muted'}"
                style={on ? 'background: color-mix(in oklab, var(--role) 16%, var(--surface))' : ''}
                aria-pressed={on}
                onclick={() => set('roles', on ? emp.roles.filter((x) => x !== r.id) : [...emp.roles, r.id])}
              >{r.name}</button>
            {/each}
          </div>
          {#if errors.roles}<span class="err">{errors.roles}</span>{/if}
        </div>
        <label class="field">
          <span class="label">Target hours / week</span>
          <input id="emp-target" class="input num" type="number" min="0" max="60" value={emp.targetHours} aria-invalid={!!errors.hours} oninput={(e) => set('targetHours', Number(e.currentTarget.value))} />
        </label>
        <label class="field">
          <span class="label">Max hours / week</span>
          <input id="emp-max" class="input num" type="number" min="0" max="60" value={emp.maxHours} aria-invalid={!!errors.hours} oninput={(e) => set('maxHours', Number(e.currentTarget.value))} />
        </label>
        <div class="field sm:col-span-2 justify-end">
          {#if errors.hours}<span class="err">{errors.hours}</span>{:else}<span class="hint">Auto-schedule aims for the target and never goes past the max.</span>{/if}
        </div>
      </div>

      <div class="mt-6 flex flex-wrap items-baseline justify-between gap-2">
        <div>
          <h3 class="text-[15px] font-bold">Availability</h3>
          <p class="hint">Drag across a day to mark when {emp.name.split(' ')[0]} can work; drag over a marked span to erase it.</p>
        </div>
      </div>
      <div class="mt-3 overflow-x-auto">
        <div class="min-w-[640px] select-none">
          <div class="ml-[148px] flex text-[10.5px] text-faint">
            {#each Array.from({ length: slots / 2 }, (_, i) => open + i * 60) as t (t)}<span class="num flex-1">{fmt(t)}</span>{/each}
          </div>
          {#each DAYS as d, day (d)}
            {@const a = emp.availability[day]}
            <div class="mt-1 flex items-center gap-2">
              <span class="w-9 text-[12px] font-semibold">{d}</span>
              <select id="preset-{day}" class="input h-7 w-[100px] text-[11.5px]" aria-label="{d} preset"
                onchange={(e) => { const p = presets[Number(e.currentTarget.value)]; if (p) { const i = idx; ws.edit((x) => (x.employees[i].availability[day] = p.r ? { ...p.r } : null)); } e.currentTarget.value = ''; }}>
                <option value="">{a ? `${fmt(a.start)}–${fmt(a.end)}` : 'Off'}</option>
                {#each presets as p, pi (p.label)}<option value={pi}>{p.label}</option>{/each}
              </select>
              <div class="flex h-7 flex-1 overflow-hidden rounded-md border border-line" role="presentation" onpointerleave={() => {}}>
                {#each Array.from({ length: slots }, (_, s) => s) as s (s)}
                  <span
                    class="cell flex-1 {preview(day, s) ? 'on' : ''} {s % 2 === 0 ? 'hr' : ''}"
                    role="presentation"
                    onpointerdown={(e) => { e.preventDefault(); down(day, s); }}
                    onpointerenter={() => enter(day, s)}
                  ></span>
                {/each}
              </div>
            </div>
          {/each}
        </div>
      </div>

      <div class="mt-6 flex items-center justify-between border-t border-line pt-4">
        <span class="hint">Changes apply immediately. Rule checks update as you type.</span>
        <button class="btn btn-sm text-short" onclick={removePerson}>Remove {emp.name.split(' ')[0]}</button>
      </div>
    </section>
  {:else}
    <section class="panel grid place-items-center p-10 text-center">
      <div>
        <h3 class="text-[16px] font-bold">No one on the team yet</h3>
        <p class="hint mt-1 mb-3">Add people, their roles and when they can work; then auto-schedule.</p>
        <button class="btn btn-primary" onclick={addPerson}>Add the first person</button>
      </div>
    </section>
  {/if}
</div>

<style>
  .cell { background: var(--sunk); cursor: cell; border-left: 1px solid transparent; }
  .cell.hr { border-left-color: var(--surface); }
  .cell.on { background: color-mix(in oklab, var(--ok) 55%, var(--surface)); }
  .cell:hover { filter: brightness(0.95); }
</style>
