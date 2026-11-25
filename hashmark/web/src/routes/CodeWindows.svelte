<script lang="ts">
  // Code windows: template list + editor (buttons, label groups) with a live, read-only grid preview.
  import { onMount } from 'svelte';
  import { api, unwrap, reason, ApiError } from '../lib/api/client';
  import type { Button as Btn, CodeWindow, CodeWindowSummary, ColorToken, LabelGroup, SimEvent } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { COLOR_TOKENS, COLOR_NAMES, cvar, hotkeyOf, RESERVED_KEYS } from '../lib/codes';
  import CodeGrid from '../lib/hm/CodeGrid.svelte';
  import RowMenu from '../lib/hm/RowMenu.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import Kbd from '../lib/components/Kbd.svelte';

  type Kind = 'instance' | 'toggle' | 'label';
  type Row = { key: number; id?: number; name: string; kind: Kind; hotkey: string | null; color: ColorToken; lead: string; lag: string; group: string; sim: SimEvent | ''; gkey: number | null };
  type Group = { key: number; id?: number; name: string };
  const SIM_EVENTS: SimEvent[] = ['shot', 'goal', 'corner', 'free_kick', 'throw_in', 'foul', 'offside', 'cross', 'tackle', 'save'];

  const list = new Resource<CodeWindowSummary[]>(() => unwrap(api.GET('/api/code-windows')));
  let selId = $state<number | null>(null);
  let docState = $state<'idle' | 'loading' | 'error' | 'ready'>('idle');
  let version = $state(0);
  let wname = $state('');
  let rows = $state<Row[]>([]);
  let groups = $state<Group[]>([]);
  let dirty = $state(false);
  let saving = $state(false);
  let serverErrors = $state<string[]>([]);
  let toDelete = $state<CodeWindowSummary | null>(null);
  let removeRow = $state<Row | null>(null);
  let k = 0;

  onMount(async () => {
    await list.load();
    const q = Number(router.query.get('id'));
    if (router.query.get('new') === '1') void createWindow(false);
    else if (q) void openDoc(q);
    else if (list.data?.[0]) void openDoc(list.data[0].id);
  });

  function fromDoc(d: CodeWindow) {
    version = d.version;
    wname = d.name;
    groups = d.label_groups.map((g) => ({ key: ++k, id: g.id, name: g.name }));
    rows = [
      ...d.buttons.map((b): Row => ({ key: ++k, id: b.id, name: b.name, kind: b.kind, hotkey: b.hotkey ?? null, color: b.color_token, lead: String((b.lead_ms ?? 5000) / 1000), lag: String((b.lag_ms ?? 5000) / 1000), group: b.exclusive_group ?? '', sim: b.sim_event ?? '', gkey: null })),
      ...d.label_groups.flatMap((g, gi) => g.labels.map((l): Row => ({ key: ++k, id: l.id, name: l.name, kind: 'label', hotkey: l.hotkey ?? null, color: l.color_token, lead: '5', lag: '5', group: '', sim: '', gkey: groups[gi]?.key ?? null }))),
    ];
    dirty = false;
    serverErrors = [];
  }
  async function openDoc(id: number) {
    selId = id;
    docState = 'loading';
    router.setQuery({ id: String(id), new: null });
    try {
      fromDoc(await unwrap(api.GET('/api/code-windows/{codeWindowId}', { params: { path: { codeWindowId: id } } })));
      docState = 'ready';
    } catch {
      docState = 'error';
    }
  }
  async function createWindow(football: boolean) {
    try {
      const d = await unwrap(api.POST('/api/code-windows', { body: football ? { name: 'Football', from_template: 'football' } : { name: 'New code window', buttons: [], label_groups: [] } }));
      await list.load();
      selId = d.id;
      fromDoc(d);
      docState = 'ready';
      router.setQuery({ id: String(d.id), new: null });
      toasts.success('Code window created.');
    } catch (e) {
      toasts.error(`Couldn't create the code window. ${reason(e)}`);
    }
  }

  // ---- document <-> API shape
  function ms(v: string): number {
    return Math.round(Number(v) * 1000);
  }
  function toWrite() {
    const buttons: Btn[] = rows
      .filter((r) => r.kind !== 'label')
      .map((r) => ({
        ...(r.id ? { id: r.id } : {}),
        name: r.name.trim(),
        kind: r.kind as 'instance' | 'toggle',
        hotkey: r.hotkey,
        color_token: r.color,
        lead_ms: r.kind === 'instance' ? ms(r.lead) : 0,
        lag_ms: r.kind === 'instance' ? ms(r.lag) : 0,
        exclusive_group: r.kind === 'toggle' && r.group.trim() ? r.group.trim() : null,
        sim_event: r.sim || null,
      }));
    const label_groups: LabelGroup[] = groups.map((g) => ({
      ...(g.id ? { id: g.id } : {}),
      name: g.name.trim(),
      labels: rows.filter((r) => r.kind === 'label' && r.gkey === g.key).map((r) => ({ ...(r.id ? { id: r.id } : {}), name: r.name.trim(), hotkey: r.hotkey, color_token: r.color })),
    }));
    return { name: wname.trim(), version, buttons, label_groups };
  }
  const preview = $derived.by<CodeWindow>(() => {
    const w = toWrite();
    return { id: 0, version: w.version, name: w.name, label_groups: w.label_groups.map((g, gi) => ({ ...g, labels: g.labels.map((l, li) => ({ ...l, id: l.id ?? -1000 - gi * 50 - li })) })), buttons: w.buttons.map((b, i) => ({ ...b, id: b.id ?? -1 - i })) };
  });

  // ---- inline validation (form hints; the API is the authority and re-validates)
  const problems = $derived.by(() => {
    const p: Record<number, string> = {};
    const seen = new Map<string, string>();
    for (const r of rows) {
      if (!r.name.trim()) p[r.key] = 'Name is required.';
      else if (r.hotkey && RESERVED_KEYS.includes(r.hotkey)) p[r.key] = `${r.hotkey} is reserved for transport (J, K, L).`;
      else if (r.hotkey && seen.has(r.hotkey)) p[r.key] = `${r.hotkey} is already used by ${seen.get(r.hotkey)}`;
      else if (r.kind === 'instance' && [r.lead, r.lag].some((v) => !(Number(v) >= 0 && Number(v) <= 120))) p[r.key] = 'Lead and lag are 0 to 120 s.';
      else if (r.kind === 'label' && r.gkey == null) p[r.key] = 'Pick a label group.';
      if (r.hotkey && !seen.has(r.hotkey)) seen.set(r.hotkey, r.name || 'another button');
    }
    return p;
  });
  const groupProblems = $derived(groups.filter((g) => !g.name.trim()).length);
  const problemCount = $derived(Object.keys(problems).length + groupProblems + (wname.trim() ? 0 : 1));

  async function save() {
    if (selId == null || problemCount || saving) return;
    saving = true;
    serverErrors = [];
    try {
      fromDoc(await unwrap(api.PUT('/api/code-windows/{codeWindowId}', { params: { path: { codeWindowId: selId } }, body: toWrite() })));
      toasts.success('Saved');
      void list.load();
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) toasts.error('Someone else saved this window. Reload to see their changes.', { label: 'Reload', run: () => selId && openDoc(selId) });
      else if (e instanceof ApiError && e.status === 422) serverErrors = [e.message, ...Object.values(e.problem?.errors ?? {}).flat()];
      else toasts.error(`Couldn't save. ${reason(e)}`);
    } finally {
      saving = false;
    }
  }
  async function doDelete() {
    if (!toDelete) return;
    try {
      await unwrap(api.DELETE('/api/code-windows/{codeWindowId}', { params: { path: { codeWindowId: toDelete.id } } }));
      toasts.success('Code window deleted.');
      if (selId === toDelete.id) {
        selId = null;
        docState = 'idle';
      }
      toDelete = null;
      await list.load();
    } catch (e) {
      toasts.error(`Couldn't delete. ${reason(e)}`);
    }
  }

  // ---- row editing
  function touch() {
    dirty = true;
  }
  function addRow(kind: Kind) {
    rows.push({ key: ++k, name: '', kind, hotkey: null, color: COLOR_TOKENS[rows.length % 10] as ColorToken, lead: '5', lag: '5', group: '', sim: '', gkey: kind === 'label' ? (groups[0]?.key ?? null) : null });
    touch();
  }
  function move(r: Row, d: -1 | 1) {
    const i = rows.indexOf(r);
    const j = i + d;
    if (j < 0 || j >= rows.length) return;
    [rows[i], rows[j]] = [rows[j]!, rows[i]!];
    touch();
    queueMicrotask(() => document.querySelector<HTMLElement>(`[data-row-key="${r.key}"] input`)?.focus());
  }
  function captureKey(e: KeyboardEvent, r: Row) {
    if (e.key === 'Tab' || e.key === 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Backspace' || e.key === 'Delete') {
      r.hotkey = null;
      touch();
      return;
    }
    const h = hotkeyOf(e);
    if (h) {
      r.hotkey = h;
      touch();
    }
  }
  function rowKey(e: KeyboardEvent, r: Row) {
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      move(r, e.key === 'ArrowUp' ? -1 : 1);
    } else if (e.key === 'Delete' && e.target === e.currentTarget) {
      e.preventDefault();
      removeRow = r;
    }
  }
  function addGroup() {
    groups.push({ key: ++k, name: 'New group' });
    touch();
  }
  let chipDraft = $state<Record<number, string>>({});
  function addLabel(g: Group) {
    const n = (chipDraft[g.key] ?? '').trim();
    if (!n) return;
    rows.push({ key: ++k, name: n, kind: 'label', hotkey: null, color: 'code-10', lead: '5', lag: '5', group: '', sim: '', gkey: g.key });
    chipDraft[g.key] = '';
    touch();
  }
  function onkeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void save();
    }
  }
  const groupNames = $derived([...new Set(rows.filter((r) => r.kind === 'toggle' && r.group.trim()).map((r) => r.group.trim()))]);
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-[1400px] flex-col gap-4 px-6 py-6">
  <h1 class="text-xl font-[650]">Code windows</h1>
  {#if list.error}
    <div class="u-card p-6" data-state="error"><ErrorState message="Couldn't load code windows." onretry={() => list.load()} /></div>
  {:else if !list.data}
    <div class="u-card p-3" aria-busy="true"><table class="w-full"><tbody><SkeletonRows rows={6} cols={4} /></tbody></table></div>
  {:else if list.data.length === 0}
    <div class="u-card p-8">
      <EmptyState title="No code windows yet" message="A code window is the set of buttons you press while coding.">
        {#snippet action()}
          <div class="flex gap-2"><Button variant="primary" onclick={() => createWindow(false)}>New code window</Button><Button onclick={() => createWindow(true)}>Start from football template</Button></div>
        {/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="flex items-start gap-4">
      <nav class="u-card w-60 flex-none p-2" aria-label="Code windows">
        <ul class="flex flex-col gap-0.5">
          {#each list.data as w (w.id)}
            <li class="flex items-center gap-1">
              <button type="button" class="flex flex-1 flex-col rounded-sm px-2 py-1.5 text-left {selId === w.id ? 'bg-accent-soft text-accent-ink' : 'hover:bg-surface-2'}" aria-current={selId === w.id ? 'true' : undefined} onclick={() => openDoc(w.id)}>
                <span class="font-medium">{w.name}</span><span class="text-xs {selId === w.id ? '' : 'text-ink-3'}">{w.button_count} buttons · {w.match_count} sessions</span>
              </button>
              <RowMenu label="Actions for {w.name}" items={[{ label: 'Delete', danger: true, run: () => (toDelete = w) }]} />
            </li>
          {/each}
        </ul>
        <div class="mt-2 flex flex-col gap-1.5 border-t border-line pt-2">
          <Button size="sm" onclick={() => createWindow(false)}>New</Button>
          <Button size="sm" variant="ghost" onclick={() => createWindow(true)}>Start from football template</Button>
        </div>
      </nav>

      <section class="u-card min-w-0 flex-1 p-4" aria-label="Editor">
        {#if docState === 'loading'}
          <table class="w-full" aria-busy="true"><tbody><SkeletonRows rows={8} cols={6} /></tbody></table>
        {:else if docState === 'error'}
          <div data-state="error"><ErrorState message="Couldn't load this code window." onretry={() => selId && openDoc(selId)} /></div>
        {:else if docState === 'idle'}
          <p class="py-10 text-center text-ink-2">Pick a code window to edit.</p>
        {:else}
          <div class="flex items-end gap-3">
            <Input label="Window name" bind:value={wname} oninput={touch} class="w-72" error={wname.trim() ? null : 'Name is required.'} />
            <div class="flex-1"></div>
            {#if problemCount}<span class="text-xs text-danger-ink">{problemCount} problem{problemCount === 1 ? '' : 's'}</span>{:else if dirty}<span class="text-xs text-ink-3">Unsaved changes</span>{/if}
            <Button variant="primary" loading={saving} disabled={problemCount > 0} onclick={save} title="Save (Ctrl+S)">Save</Button>
          </div>
          {#if serverErrors.length}<ul class="mt-2 rounded-sm bg-danger-soft p-2 text-xs text-danger-ink" role="alert">{#each serverErrors as m, i (i)}<li>{m}</li>{/each}</ul>{/if}

          <h2 class="u-section-h mt-5">Buttons</h2>
          <div class="overflow-x-auto">
            <table class="u-table" data-testid="buttons-table">
              <caption class="sr-only">Buttons (Alt+Up/Down moves a row)</caption>
              <thead><tr><th>Name</th><th>Kind</th><th>Hotkey</th><th>Colour</th><th>Lead / lag (s)</th><th>Group</th><th><span class="sr-only">Actions</span></th></tr></thead>
              <tbody>
                {#each rows as r, i (r.key)}
                  <tr data-row-key={r.key} tabindex="0" onkeydown={(e) => rowKey(e, r)} class="align-top">
                    <td class="py-1">
                      <label class="sr-only" for="n-{r.key}">Name, row {i + 1}</label>
                      <input id="n-{r.key}" class="u-input w-36 {problems[r.key] ? 'u-invalid' : ''}" bind:value={r.name} oninput={touch} aria-describedby={problems[r.key] ? `p-${r.key}` : undefined} />
                      {#if problems[r.key]}<p id="p-{r.key}" class="mt-0.5 w-48 text-2xs text-danger-ink">{problems[r.key]}</p>{/if}
                    </td>
                    <td class="py-1">
                      <label class="sr-only" for="k-{r.key}">Kind, {r.name || `row ${i + 1}`}</label>
                      <select id="k-{r.key}" class="u-input u-select w-28" bind:value={r.kind} onchange={() => { if (r.kind === 'label' && r.gkey == null) r.gkey = groups[0]?.key ?? null; touch(); }}>
                        <option value="instance">instance</option><option value="toggle">toggle</option><option value="label">label</option>
                      </select>
                    </td>
                    <td class="py-1">
                      <button type="button" class="u-input flex w-24 items-center gap-1" aria-label="Hotkey for {r.name || `row ${i + 1}`}: {r.hotkey ?? 'none'}. Focus and press a key; Backspace clears." onkeydown={(e) => captureKey(e, r)}>
                        {#if r.hotkey}<Kbd>{r.hotkey}</Kbd>{:else}<span class="text-ink-3">Press key</span>{/if}
                      </button>
                    </td>
                    <td class="py-1">
                      <div role="radiogroup" aria-label="Colour for {r.name || `row ${i + 1}`}" class="grid w-[150px] grid-cols-5 gap-1 py-1">
                        {#each COLOR_TOKENS as c (c)}
                          <button type="button" role="radio" aria-checked={r.color === c} aria-label={COLOR_NAMES[c]} tabindex={r.color === c ? 0 : -1} class="h-code grid h-5 w-5 place-items-center rounded-xs text-2xs {r.color === c ? 'ring-2 ring-ink ring-offset-1' : ''}" style={cvar(c)}
                            onclick={() => { r.color = c; touch(); }}
                            onkeydown={(e) => { const d = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0; if (!d) return; e.preventDefault(); const n = COLOR_TOKENS[(COLOR_TOKENS.indexOf(r.color) + d + 10) % 10]!; r.color = n; touch(); (e.currentTarget as HTMLElement).parentElement?.querySelector<HTMLElement>(`[aria-label="${COLOR_NAMES[n]}"]`)?.focus(); }}
                          >{#if r.color === c}<svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M2 5l2 2 4-4" stroke="currentColor" stroke-width="1.6" fill="none" /></svg>{/if}</button>
                        {/each}
                      </div>
                    </td>
                    <td class="py-1">
                      {#if r.kind === 'instance'}
                        <span class="flex items-center gap-1">
                          <label class="sr-only" for="ld-{r.key}">Lead seconds</label><input id="ld-{r.key}" class="u-input num w-14" inputmode="decimal" bind:value={r.lead} oninput={touch} />
                          <label class="sr-only" for="lg-{r.key}">Lag seconds</label><input id="lg-{r.key}" class="u-input num w-14" inputmode="decimal" bind:value={r.lag} oninput={touch} />
                        </span>
                        <p class="mt-0.5 text-2xs text-ink-3">Window is {r.lead} s before to {r.lag} s after the press</p>
                      {:else}<span class="text-ink-3">n/a</span>{/if}
                    </td>
                    <td class="py-1">
                      {#if r.kind === 'toggle'}
                        <label class="sr-only" for="g-{r.key}">Exclusive group</label>
                        <input id="g-{r.key}" class="u-input w-32" list="excl-groups" bind:value={r.group} oninput={touch} placeholder="Exclusive group" />
                        <p class="mt-0.5 text-2xs text-ink-3">Toggles in the same group never overlap</p>
                      {:else if r.kind === 'label'}
                        <label class="sr-only" for="lgp-{r.key}">Label group</label>
                        <select id="lgp-{r.key}" class="u-input u-select w-32" value={String(r.gkey ?? '')} onchange={(e) => { r.gkey = Number((e.currentTarget as HTMLSelectElement).value) || null; touch(); }}>
                          <option value="">Pick group</option>
                          {#each groups as g (g.key)}<option value={String(g.key)}>{g.name}</option>{/each}
                        </select>
                      {:else}
                        <label class="sr-only" for="se-{r.key}">Scored as (practice mode)</label>
                        <select id="se-{r.key}" class="u-input u-select w-32" bind:value={r.sim} onchange={touch}>
                          <option value="">Not scored</option>
                          {#each SIM_EVENTS as s (s)}<option value={s}>{s.replace('_', ' ')}</option>{/each}
                        </select>
                      {/if}
                    </td>
                    <td class="py-1 text-right">
                      <RowMenu label="Actions for {r.name || `row ${i + 1}`}" items={[{ label: 'Move up', run: () => move(r, -1) }, { label: 'Move down', run: () => move(r, 1) }, { label: 'Remove', danger: true, run: () => (removeRow = r) }]} />
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
            <datalist id="excl-groups">{#each groupNames as g (g)}<option value={g}></option>{/each}</datalist>
          </div>
          <div class="mt-2 flex gap-2"><Button size="sm" onclick={() => addRow('instance')}>Add button</Button><Button size="sm" onclick={() => addRow('toggle')}>Add toggle</Button></div>

          <h2 class="u-section-h mt-6">Label groups</h2>
          <div class="flex flex-col gap-3">
            {#each groups as g (g.key)}
              <div class="flex flex-wrap items-center gap-2 rounded-md border border-line p-2">
                <label class="sr-only" for="gn-{g.key}">Group name</label>
                <input id="gn-{g.key}" class="u-input w-36 font-medium {g.name.trim() ? '' : 'u-invalid'}" bind:value={g.name} oninput={touch} />
                {#each rows.filter((r) => r.kind === 'label' && r.gkey === g.key) as l (l.key)}
                  <span class="h-code-outline inline-flex h-6 items-center gap-1 rounded-full pl-2.5 pr-1 text-xs" style={cvar(l.color)}>
                    {l.name || 'Unnamed'}
                    <button type="button" class="grid h-4 w-4 place-items-center rounded-full hover:bg-surface-3" aria-label="Remove label {l.name}" onclick={() => { rows = rows.filter((x) => x.key !== l.key); touch(); }}>x</button>
                  </span>
                {/each}
                <label class="sr-only" for="nl-{g.key}">New label in {g.name}</label>
                <input id="nl-{g.key}" class="u-input h-7 w-32" placeholder="Add label + Enter" bind:value={chipDraft[g.key]} onkeydown={(e) => e.key === 'Enter' && (e.preventDefault(), addLabel(g))} />
                <div class="flex-1"></div>
                <button type="button" class="u-btn u-btn-ghost h-7 px-2 text-xs" onclick={() => { rows = rows.filter((r) => r.gkey !== g.key || r.kind !== 'label'); groups = groups.filter((x) => x.key !== g.key); touch(); }}>Remove group</button>
              </div>
            {/each}
            <Button size="sm" class="w-fit" onclick={addGroup}>Add label group</Button>
          </div>
        {/if}
      </section>

      {#if docState === 'ready'}
        <aside class="u-card w-[340px] flex-none p-3" aria-label="Preview">
          <h2 class="text-base font-semibold">Preview</h2>
          <p class="text-xs text-ink-3">How the grid looks on the Code screen.</p>
          <CodeGrid win={preview} readonly />
        </aside>
      {/if}
    </div>
  {/if}
</div>

<ConfirmDialog open={toDelete != null} title="Delete code window" message="Delete this code window? Sessions keep their coded instances." confirmLabel="Delete" danger onconfirm={doDelete} oncancel={() => (toDelete = null)} />
<ConfirmDialog open={removeRow != null} title="Remove button" message="Remove {removeRow?.name || 'this button'} from the window? Saved instances keep their code." confirmLabel="Remove" danger
  onconfirm={() => { rows = rows.filter((r) => r.key !== removeRow?.key); removeRow = null; touch(); }} oncancel={() => (removeRow = null)} />
