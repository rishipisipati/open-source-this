<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import type { PreviewResult, Template, TemplateInput, TemplateList } from '../lib/api/types';
  import { toasts } from '../lib/stores/toast.svelte';
  import { debounce } from '../lib/debounce';
  import { isTyping } from '../lib/components/rowNav';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Tabs from '../lib/components/Tabs.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';

  // Template editor. Validation, generation and ideal paths all come from the API
  // (/api/templates/preview); this screen only collects the fields and renders the result.
  type ParamRow = { name: string; min: string; max: string; nonzero: boolean };
  type Draft = { id: number | null; workspace_id: number; pattern: string; params: ParamRow[]; derived: string; solMin: string; solMax: string };

  let list = $state<TemplateList | null>(null);
  let listError = $state(false);
  let tab = $state('');
  let filter = $state('');
  let draft = $state<Draft | null>(null);
  let preview = $state<PreviewResult | null>(null);
  let previewFailed = $state(false);
  let previewBusy = $state(false);
  let saving = $state(false);
  let saveErr = $state<string | null>(null);
  let confirmDelete = $state(false);
  let deleting = $state(false);
  let filterEl: HTMLInputElement | null = $state(null);
  let patternEl: HTMLInputElement | null = $state(null);

  const ws = $derived(list?.workspaces.find((w) => String(w.id) === tab));
  const shown = $derived((ws?.templates ?? []).filter((t) => !filter.trim() || t.pattern.toLowerCase().includes(filter.trim().toLowerCase())));
  const LETTERS = 'abcdefghijklmnopqrstuvw';

  function toDraft(t: Template): Draft {
    return {
      id: t.id,
      workspace_id: t.workspace_id,
      pattern: t.pattern,
      params: t.params.map((p) => ({ name: p.name, min: String(p.min), max: String(p.max), nonzero: p.nonzero })),
      derived: t.derived,
      solMin: String(t.solution.min),
      solMax: String(t.solution.max),
    };
  }
  function blank(workspaceId: number): Draft {
    return {
      id: null,
      workspace_id: workspaceId,
      pattern: '{a}x + {b} = {c}',
      params: [
        { name: 'a', min: '2', max: '9', nonzero: true },
        { name: 'b', min: '-9', max: '9', nonzero: true },
        { name: 'c', min: '-100', max: '100', nonzero: false },
      ],
      derived: 'c',
      solMin: '-10',
      solMax: '10',
    };
  }

  /** Whole-number fields; null marks the first one that is not. */
  const whole = (s: string) => (/^\s*-?\d+\s*$/.test(s) ? Number(s) : NaN);
  const input = $derived.by((): TemplateInput | null => {
    if (!draft) return null;
    const params = draft.params.map((p) => ({ name: p.name.trim(), min: whole(p.min), max: whole(p.max), nonzero: p.nonzero }));
    const sol = { min: whole(draft.solMin), max: whole(draft.solMax) };
    if (params.some((p) => Number.isNaN(p.min) || Number.isNaN(p.max)) || Number.isNaN(sol.min) || Number.isNaN(sol.max)) return null;
    return { workspace_id: draft.workspace_id, pattern: draft.pattern, params, derived: draft.derived, solution: sol };
  });
  const err = $derived(preview && !preview.ok ? preview.error : undefined);
  const fieldOf = (f: string | undefined) => (f === 'pattern' ? 'pattern' : f === 'derived' ? 'derived' : f?.startsWith('solution') ? 'solution' : f ? 'other' : null);

  async function loadList(selectId?: number) {
    listError = false;
    try {
      list = await unwrap(api.GET('/api/templates'));
      if (!list.workspaces.some((w) => String(w.id) === tab)) {
        tab = String((list.workspaces.find((w) => w.templates.length) ?? list.workspaces[0])?.id ?? '');
      }
      const all = list.workspaces.flatMap((w) => w.templates);
      const pick = all.find((t) => t.id === (selectId ?? draft?.id)) ?? ws?.templates[0];
      if (pick) {
        tab = String(pick.workspace_id);
        draft = toDraft(pick);
      } else draft = null;
    } catch {
      listError = true;
    }
  }
  onMount(() => void loadList());

  function pickTab(v: string) {
    tab = v;
    filter = '';
    const first = list?.workspaces.find((w) => String(w.id) === v)?.templates[0];
    draft = first ? toDraft(first) : null;
    saveErr = null;
  }

  async function newTemplate() {
    if (!ws) return;
    draft = blank(ws.id);
    saveErr = null;
    await tick();
    patternEl?.focus();
    patternEl?.select();
  }

  // Live preview, 300 ms after the last edit.
  let pseq = 0;
  const runPreview = debounce(async (body: TemplateInput) => {
    const my = ++pseq;
    previewBusy = true;
    try {
      const r = await unwrap(api.POST('/api/templates/preview', { body: { ...body, seed: 1 } }));
      if (my !== pseq) return;
      preview = r;
      previewFailed = false;
    } catch {
      if (my === pseq) previewFailed = true;
    } finally {
      if (my === pseq) previewBusy = false;
    }
  }, 300);
  $effect(() => {
    const body = input;
    if (body) runPreview($state.snapshot(body) as TemplateInput);
  });
  onMount(() => () => runPreview.cancel());

  function addParam() {
    if (!draft) return;
    const used = new Set(draft.params.map((p) => p.name));
    const name = [...LETTERS].find((l) => !used.has(l)) ?? '';
    draft.params.push({ name, min: '-9', max: '9', nonzero: true });
  }

  async function save() {
    if (!draft || saving) return;
    if (!input) {
      saveErr = 'Every range needs whole numbers.';
      return;
    }
    saving = true;
    saveErr = null;
    try {
      const body = $state.snapshot(input) as TemplateInput;
      const t =
        draft.id == null
          ? await unwrap(api.POST('/api/templates', { body }))
          : await unwrap(api.PUT('/api/templates/{templateId}', { params: { path: { templateId: draft.id } }, body }));
      toasts.success('Template saved.');
      await loadList(t.id);
    } catch (e) {
      saveErr = e instanceof ApiError && e.status === 422 ? e.message : 'Template not saved. The server did not answer. Try again.';
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!draft?.id) return;
    deleting = true;
    try {
      await unwrap(api.DELETE('/api/templates/{templateId}', { params: { path: { templateId: draft.id } } }));
      confirmDelete = false;
      toasts.success('Template deleted.');
      draft = null;
      await loadList();
    } catch {
      toasts.error('Template not deleted. Try again.');
    } finally {
      deleting = false;
    }
  }

  function onListKey(e: KeyboardEvent) {
    const i = shown.findIndex((t) => t.id === draft?.id);
    const j = e.key === 'ArrowDown' ? i + 1 : e.key === 'ArrowUp' ? i - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? shown.length - 1 : null;
    if (j == null) return;
    e.preventDefault();
    const t = shown[Math.max(0, Math.min(shown.length - 1, j))];
    if (t) draft = toDraft(t);
    void tick().then(() => document.getElementById(`tpl-${t?.id}`)?.focus());
  }

  function onWindowKey(e: KeyboardEvent) {
    if (document.querySelector('[aria-modal="true"]')) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void save();
      return;
    }
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e)) return;
    if (e.key === 'n') {
      e.preventDefault();
      void newTemplate();
    } else if (e.key === '/') {
      e.preventDefault();
      filterEl?.focus();
    }
  }
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-6 py-8">
  <div class="flex flex-wrap items-center justify-between gap-4">
    <h1 class="text-xl font-semibold">Problem templates</h1>
    {#if list}<Button onclick={newTemplate} aria-keyshortcuts="n">New template <Kbd>n</Kbd></Button>{/if}
  </div>

  {#if listError}
    <ErrorState title="Templates did not load" message="The server did not answer. Try again." onretry={() => loadList()} />
  {:else if !list}
    <div class="grid gap-6 min-[900px]:grid-cols-[320px_minmax(0,1fr)]" aria-busy="true" aria-label="Loading templates">
      <div class="u-card flex flex-col gap-4 p-4" aria-hidden="true">{#each [0, 1, 2, 3] as i (i)}<Skeleton width="80%" height={14} />{/each}</div>
      <div class="u-card flex flex-col gap-4 p-6" aria-hidden="true">{#each [0, 1, 2, 3, 4] as i (i)}<Skeleton width="{60 - i * 6}%" height={16} />{/each}</div>
    </div>
  {:else}
    <Tabs
      label="Workspaces"
      idPrefix="tpl"
      bind:value={() => tab, pickTab}
      tabs={list.workspaces.map((w) => ({ value: String(w.id), label: w.name, count: w.templates.length }))}
    />
    {#each list.workspaces as w (w.id)}
      {#if String(w.id) !== tab}<div id="tpl-panel-{w.id}" role="tabpanel" aria-labelledby="tpl-tab-{w.id}" hidden></div>{/if}
    {/each}
    <div id="tpl-panel-{tab}" role="tabpanel" aria-labelledby="tpl-tab-{tab}" class="grid items-start gap-6 min-[900px]:grid-cols-[320px_minmax(0,1fr)]">
      <section class="u-card flex flex-col gap-3 p-4" aria-label="Templates">
        <Input label="Filter templates" hideLabel placeholder="Filter by pattern" bind:value={filter} bind:el={filterEl} />
        {#if (ws?.templates.length ?? 0) === 0}
          <EmptyState compact title="No templates in this workspace" message="Create one to give students problems here.">
            {#snippet action()}<Button variant="primary" onclick={newTemplate}>New template</Button>{/snippet}
          </EmptyState>
        {:else if shown.length === 0}
          <p class="px-2 py-4 text-sm text-ink-2">No template matches "{filter}".</p>
        {:else}
          <ul role="listbox" aria-label="Templates in {ws?.name}" class="flex flex-col gap-1" tabindex="-1" onkeydown={onListKey}>
            {#each shown as t (t.id)}
              {@const sel = draft?.id === t.id}
              <li
                id="tpl-{t.id}"
                role="option"
                aria-selected={sel}
                tabindex={sel || (draft?.id == null && t === shown[0]) ? 0 : -1}
                class="flex cursor-pointer flex-col gap-0.5 rounded-md px-3 py-2 {sel ? 'bg-accent-soft' : 'hover:bg-surface-2'}"
                onclick={() => (draft = toDraft(t))}
                onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), (draft = toDraft(t)))}
              >
                <span class="num text-sm text-ink">{t.pattern}</span>
                <span class="text-xs text-ink-2">{t.skills.map((s) => s.name).join(', ')}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      {#if draft}
        <div class="flex min-w-0 flex-col gap-6">
          <form class="u-card flex flex-col gap-5 p-6" aria-labelledby="editor-h" onsubmit={(e) => (e.preventDefault(), save())} novalidate>
            <h2 id="editor-h" class="text-base font-semibold">{draft.id == null ? 'New template' : 'Edit template'}</h2>
            <Input
              label="Pattern"
              bind:value={draft.pattern}
              bind:el={patternEl}
              class="[&_input]:font-mono [&_input]:text-base"
              spellcheck="false"
              autocomplete="off"
              error={fieldOf(err?.field) === 'pattern' ? err?.message : null}
              helper="Write numbers as {'{a}'} to {'{w}'} and the unknown as x."
            />

            <div>
              <table class="u-table">
                <caption class="sr-only">Parameter ranges</caption>
                <thead><tr><th scope="col">Name</th><th scope="col">Min</th><th scope="col">Max</th><th scope="col">Nonzero</th><th scope="col"><span class="sr-only">Remove</span></th></tr></thead>
                <tbody>
                  {#each draft.params as p, i (i)}
                    <tr>
                      <td class="py-1"><input class="u-input num h-8 w-14" aria-label="Parameter {i + 1} name" maxlength="1" bind:value={p.name} /></td>
                      <td class="py-1"><input class="u-input num h-8 w-24 text-right" aria-label="{p.name || 'Parameter'} min" inputmode="numeric" bind:value={p.min} /></td>
                      <td class="py-1"><input class="u-input num h-8 w-24 text-right" aria-label="{p.name || 'Parameter'} max" inputmode="numeric" bind:value={p.max} /></td>
                      <td class="py-1"><input type="checkbox" class="h-4 w-4 accent-[var(--u-accent)]" aria-label="{p.name || 'Parameter'} nonzero" bind:checked={p.nonzero} /></td>
                      <td class="py-1 text-right">
                        <Button variant="ghost" size="sm" onclick={() => draft?.params.splice(i, 1)} aria-label="Remove {p.name || 'parameter'}">Remove</Button>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
              <div class="mt-2"><Button variant="ghost" size="sm" onclick={addParam}>Add parameter</Button></div>
            </div>

            <div class="grid gap-4 sm:grid-cols-3">
              <div class="flex flex-col gap-1">
                <Select
                  label="Derived parameter"
                  bind:value={draft.derived}
                  options={draft.params.map((p) => ({ value: p.name, label: p.name || '(unnamed)' }))}
                />
                <p class="text-xs text-ink-3">Set so the solution lands in range.</p>
                {#if fieldOf(err?.field) === 'derived'}<p role="alert" class="text-xs text-danger-ink">{err?.message}</p>{/if}
              </div>
              <Input label="Solution range min" inputmode="numeric" numeric bind:value={draft.solMin} error={fieldOf(err?.field) === 'solution' ? err?.message : null} />
              <Input label="Solution range max" inputmode="numeric" numeric bind:value={draft.solMax} />
            </div>

            {#if !input}<p role="alert" class="text-sm text-danger-ink">Every range needs whole numbers.</p>{/if}
            {#if saveErr}<p role="alert" class="text-sm text-danger-ink">{saveErr}</p>{/if}
            <div class="flex flex-wrap items-center gap-2">
              <Button type="submit" variant="primary" loading={saving} aria-keyshortcuts="Control+S">Save template</Button>
              {#if draft.id != null}<Button onclick={() => (confirmDelete = true)}>Delete template</Button>{/if}
            </div>
          </form>

          <section class="u-card p-6" aria-label="Preview" aria-busy={preview == null && !previewFailed ? 'true' : undefined}>
            <div class="flex items-baseline justify-between gap-4">
              <h2 class="text-base font-semibold">Preview</h2>
              <p class="text-xs text-ink-2" aria-live="polite">
                {#if previewBusy}Generating{:else if preview?.ok}{preview.instances.length} {preview.instances.length === 1 ? "problem" : "problems"} generated{/if}
              </p>
            </div>
            {#if previewFailed}
              <div class="mt-4"><ErrorState title="Preview did not load" message="The server did not answer." onretry={() => input && runPreview($state.snapshot(input) as TemplateInput)} /></div>
            {:else if preview == null}
              <div class="mt-4 flex flex-col gap-4" aria-hidden="true">{#each [0, 1, 2, 3, 4] as i (i)}<Skeleton width="{50 - i * 4}%" height={16} />{/each}</div>
            {:else if !preview.ok}
              <p class="mt-4 text-sm text-ink-2">
                {#if fieldOf(err?.field) === 'other'}<span class="text-danger-ink">{err?.message}</span>{:else}Fix the field marked above to see problems.{/if}
              </p>
            {:else}
              {#if preview.skills.length}
                <p class="mt-1 text-xs text-ink-2">Practices {preview.skills.map((s) => s.name).join(', ')}.</p>
              {/if}
              <ol class="mt-4 flex flex-col divide-y divide-line">
                {#each preview.instances as inst, i (i)}
                  <li class="flex flex-col gap-1 py-3">
                    <div class="flex items-baseline justify-between gap-4">
                      <span class="num text-base text-ink">{inst.equation.display}</span>
                      <span class="num text-sm text-ink-2">x = {inst.solution.display}</span>
                    </div>
                    <ol class="flex flex-col gap-0.5 pl-4" aria-label="Ideal path">
                      {#each inst.path as st, k (k)}
                        <li class="flex items-baseline justify-between gap-4 text-sm">
                          <span class="num text-ink-2">{st.display}</span>
                          <span class="text-xs text-ink-3">{st.skill.name}</span>
                        </li>
                      {/each}
                    </ol>
                  </li>
                {/each}
              </ol>
            {/if}
          </section>
        </div>
      {:else if (ws?.templates.length ?? 0) > 0}
        <div class="u-card"><EmptyState message="Pick a template on the left, or create a new one." /></div>
      {/if}
    </div>
  {/if}
</div>

<ConfirmDialog
  open={confirmDelete}
  title="Delete template?"
  message="Problems already generated from it keep their text. This cannot be undone."
  confirmLabel="Delete template"
  danger
  busy={deleting}
  onconfirm={remove}
  oncancel={() => (confirmDelete = false)}
/>
