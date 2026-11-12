<script lang="ts">
  import { ws } from '../workspace.svelte';
  import { RULE_LABELS } from '../engine/rules';
  import { DAYS, type RuleSettings, type Day } from '../engine/types';
  import { addDays, fmt24 } from '../engine/time';
  import { api } from '../api';

  const fields: { k: keyof RuleSettings; label: string; hint: string; min: number; max: number }[] = [
    { k: 'minRestHours', label: 'Rest between shifts', hint: 'Fair-workweek laws commonly require 10–11h before the next shift.', min: 0, max: 16 },
    { k: 'minShiftHours', label: 'Shortest shift', hint: 'Shorter shifts get flagged; auto-schedule never makes them.', min: 1, max: 8 },
    { k: 'maxShiftHours', label: 'Longest shift', hint: 'Anything longer is an error.', min: 4, max: 16 },
    { k: 'breakAfterHours', label: 'Meal break after', hint: 'Shifts over this length get a reminder to schedule a break.', min: 3, max: 10 },
    { k: 'overtimeHours', label: 'Overtime after (week)', hint: 'Hours beyond this cost 1.5× in the labor total.', min: 20, max: 60 }
  ];

  const groups = $derived.by(() => {
    const m = new Map<string, typeof ws.violations>();
    for (const v of ws.violations) m.set(v.rule, [...(m.get(v.rule) ?? []), v]);
    const rank = { error: 0, warn: 1, info: 2 };
    return [...m.entries()].sort((a, b) => rank[a[1][0].severity] - rank[b[1][0].severity]);
  });
  const passing = $derived(Object.keys(RULE_LABELS).filter((r) => !groups.some(([g]) => g === r)));
  const sevStyle = { error: 'bg-short', warn: 'bg-warn', info: 'bg-faint' } as const;

  function jump(v: (typeof ws.violations)[number]) {
    const sh = ws.doc.shifts.find((s) => s.id === v.shiftIds[v.shiftIds.length - 1]);
    if (sh) {
      ws.day = sh.day;
      ws.selectedId = sh.id;
    } else if (v.day !== undefined) ws.day = v.day as Day;
    ws.view = 'schedule';
  }

  let copied = $state<string | null>(null);
  async function copy(id: string) {
    const url = api.feedUrl(id);
    try {
      await navigator.clipboard.writeText(url);
      copied = id;
      setTimeout(() => (copied = null), 1600);
    } catch {
      ws.say(url);
    }
  }

  function exportCsv() {
    const emp = new Map(ws.doc.employees.map((e) => [e.id, e]));
    const role = new Map(ws.doc.roles.map((r) => [r.id, r.name]));
    const rows = [['date', 'day', 'employee', 'role', 'start', 'end', 'hours', 'pinned']];
    for (const s of [...ws.doc.shifts].sort((a, b) => a.day - b.day || a.start - b.start)) {
      const d = addDays(ws.doc.weekStart, s.day);
      rows.push([d.toISOString().slice(0, 10), DAYS[s.day], emp.get(s.employeeId)?.name ?? '', role.get(s.roleId) ?? '', fmt24(s.start), fmt24(s.end), ((s.end - s.start) / 60).toFixed(1), s.pinned ? 'yes' : '']);
    }
    const csv = rows.map((r) => r.map((c) => (/[",\n]/.test(c) ? `"${c.replace(/"/g, '""')}"` : c)).join(',')).join('\n');
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([csv], { type: 'text/csv' }));
    a.download = `shiftloom-${ws.doc.weekStart}.csv`;
    a.click();
    URL.revokeObjectURL(a.href);
  }

  let confirmReset = $state(false);
</script>

<div class="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_380px]">
  <section class="panel min-w-0 overflow-hidden" aria-label="Rule checks">
    <div class="border-b border-line px-4 py-3">
      <h2 class="text-[18px] font-bold">Rule checks</h2>
      <p class="hint">Every check runs on each edit, in your browser. Click a finding to open the shift.</p>
    </div>
    <div class="grid grid-cols-3 divide-x divide-line border-b border-line text-center">
      {#each [['error', 'Errors', 'text-short'], ['warn', 'Warnings', 'text-warn'], ['info', 'Notes', 'text-muted']] as [sev, label, cls] (sev)}
        <div class="py-3"><div class="num text-[22px] font-semibold {cls}">{ws.violations.filter((v) => v.severity === sev).length}</div><div class="text-[11.5px] text-muted">{label}</div></div>
      {/each}
    </div>
    {#each groups as [rule, list] (rule)}
      <details class="border-b border-line last:border-0" open={list[0].severity === 'error'}>
        <summary class="flex cursor-pointer items-center gap-3 px-4 py-3 hover:bg-sunk/60">
          <span class="size-2.5 rounded-full {sevStyle[list[0].severity]}"></span>
          <span class="font-semibold">{RULE_LABELS[rule] ?? rule}</span>
          <span class="num ml-auto rounded-full bg-sunk px-2 text-[12px] text-muted">{list.length}</span>
        </summary>
        <ul class="flex flex-col gap-1 px-4 pb-3">
          {#each list as v, i (i)}
            <li>
              <button class="flex w-full items-center gap-3 rounded-lg px-3 py-1.5 text-left text-[13px] hover:bg-sunk" onclick={() => jump(v)}>
                <span class="num w-9 text-[11px] text-faint">{v.day !== undefined ? DAYS[v.day] : 'Week'}</span>
                <span class="flex-1">{v.message}</span>
                <span class="text-[11px] text-accent">Open →</span>
              </button>
            </li>
          {/each}
        </ul>
      </details>
    {/each}
    {#each passing as rule (rule)}
      <div class="flex items-center gap-3 border-b border-line px-4 py-3 last:border-0">
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M2 6.5l2.5 2.5L10 3.5" fill="none" stroke="var(--ok)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" /></svg>
        <span class="font-semibold">{RULE_LABELS[rule]}</span>
        <span class="ml-auto text-[12px] text-ok">Passing</span>
      </div>
    {/each}
  </section>

  <aside class="flex flex-col gap-4">
    <section class="panel p-4">
      <h3 class="text-[15px] font-bold">Publish</h3>
      {#if ws.doc.published}
        <p class="mt-1 text-[13px]">Last published <span class="num">{new Date(ws.doc.published.at).toLocaleString()}</span> with <span class="num">{ws.doc.published.shifts.length}</span> shifts.</p>
      {:else}
        <p class="mt-1 text-[13px] text-muted">This week is a draft. Publishing locks in a baseline; later edits are flagged so you can account for predictability pay.</p>
      {/if}
      <div class="mt-3 flex flex-wrap gap-2">
        <button class="btn btn-primary" onclick={() => ws.publish()}>{ws.doc.published ? 'Republish' : 'Publish week'}</button>
        <button class="btn" onclick={exportCsv}>Export CSV</button>
      </div>
      <h4 class="eyebrow mt-5 mb-2">Calendar feeds</h4>
      {#if ws.online}
        <p class="hint mb-2">Each person can subscribe to their published shifts in any calendar app.</p>
        <ul class="flex max-h-64 flex-col gap-1 overflow-y-auto">
          {#each ws.doc.employees as e (e.id)}
            <li class="flex items-center gap-2 text-[13px]">
              <span class="flex-1 truncate">{e.name}</span>
              <button class="btn btn-ghost btn-sm" onclick={() => copy(e.id)}>{copied === e.id ? 'Copied' : 'Copy iCal link'}</button>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="hint">Run the Shiftloom server (<code>docker compose up</code>) to give every employee a subscribable iCal feed. Without it, everything still works and stays in this browser.</p>
      {/if}
    </section>

    <section class="panel p-4">
      <h3 class="text-[15px] font-bold">Thresholds</h3>
      <p class="hint mb-3">Set these to match your local labor rules.</p>
      <div class="flex flex-col gap-3">
        {#each fields as f (f.k)}
          <label class="grid grid-cols-[1fr_84px] items-center gap-x-3">
            <span>
              <span class="block text-[13px] font-semibold">{f.label}</span>
              <span class="hint block">{f.hint}</span>
            </span>
            <span class="relative">
              <input id="rule-{f.k}" class="input num pr-6" type="number" min={f.min} max={f.max} value={ws.doc.rules[f.k]}
                onchange={(e) => { const v = Math.min(f.max, Math.max(f.min, Number(e.currentTarget.value) || f.min)); e.currentTarget.value = String(v); ws.edit((d) => (d.rules[f.k] = v)); }} />
              <span class="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-[12px] text-faint">h</span>
            </span>
          </label>
        {/each}
      </div>
    </section>

    <section class="panel p-4">
      <h3 class="text-[15px] font-bold">Demo data</h3>
      {#if confirmReset}
        <p class="mt-1 text-[13px]">Replace this week with the sample bakehouse? You can undo it.</p>
        <div class="mt-2 flex gap-2">
          <button class="btn btn-sm text-short" onclick={() => { ws.reset(); confirmReset = false; }}>Yes, restore sample</button>
          <button class="btn btn-sm" onclick={() => (confirmReset = false)}>Cancel</button>
        </div>
      {:else}
        <p class="hint mt-1">The sample is a fictional bakery with 8 weeks of generated sales.</p>
        <button class="btn btn-sm mt-2" onclick={() => (confirmReset = true)}>Restore sample data</button>
      {/if}
    </section>
  </aside>
</div>
