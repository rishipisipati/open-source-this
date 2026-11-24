<script lang="ts">
  // Personas (spec 5.3): list of vessels + editor drawer.
  import { onDestroy, onMount } from 'svelte';
  import { api, ApiError, reason, unwrap } from '../lib/api/client';
  import type { Persona, PersonaFields, Voice } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { router } from '../lib/router.svelte';
  import { shortcutOk } from '../lib/keys';
  import { preview } from '../lib/preview.svelte';
  import { decimal } from '../lib/format';
  import Table from '../lib/components/Table.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import Button from '../lib/components/Button.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Range from '../lib/components/Range.svelte';
  import TextArea from '../lib/components/TextArea.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';

  type Draft = Omit<PersonaFields, 'voice_id'> & { voice_id: string };

  const personas = new Resource(async () => (await unwrap(api.GET('/api/personas'))).items as Persona[]);
  const voices = new Resource(async () => (await unwrap(api.GET('/api/voices'))).items);
  const models = new Resource(async () => (await unwrap(api.GET('/api/engines'))).selectable_models);

  const columns: Column<Persona>[] = [
    { key: 'name', label: 'Name', sortable: true },
    { key: 'model', label: 'Model', sortable: true },
    { key: 'voice_name', label: 'Voice', sortable: true },
    { key: 'expressiveness', label: 'Expressiveness', sortable: true, align: 'right' },
    { key: 'actions', label: 'Actions', align: 'right' },
  ];
  let sort = $state<Sort>({ key: 'name', dir: 'ascending' });

  let editing = $state<Persona | 'new' | null>(null);
  let draft = $state<Draft>(blank());
  let initial = '';
  let errors = $state<Record<string, string>>({});
  let saving = $state(false);
  let confirmDiscard = $state(false);
  let confirmDelete = $state(false);
  let deleting = $state(false);
  let formError = $state<string | null>(null);

  const list = $derived(personas.data ?? []);
  const dirty = $derived(editing != null && JSON.stringify(draft) !== initial);
  const modelList = $derived(models.data ?? []);
  const voiceList = $derived((voices.data ?? []) as Voice[]);

  function blank(): Draft {
    return { name: '', tagline: '', greeting: '', system_prompt: '', model: '', temperature: 0.8, expressiveness: 0.5, voice_id: '' };
  }

  onMount(() => {
    void personas.load();
    void voices.load();
    void models.load();
    if (router.query.get('new') === '1') {
      router.setQuery({ new: null });
      openNew();
    }
  });
  onDestroy(() => preview.dispose());

  function openNew() {
    const fallback = voiceList.find((v) => v.is_fallback) ?? voiceList[0];
    draft = { ...blank(), model: modelList[0] ?? '', voice_id: fallback ? String(fallback.id) : '' };
    initial = JSON.stringify(draft);
    errors = {};
    formError = null;
    editing = 'new';
  }
  // Defaults that arrive after the drawer opened (models / voices still loading) do not count as edits.
  $effect(() => {
    if (editing !== 'new') return;
    const m = modelList[0];
    const v = voiceList.find((x) => x.is_fallback) ?? voiceList[0];
    if (!draft.model && m) {
      draft.model = m;
      initial = JSON.stringify({ ...JSON.parse(initial), model: m });
    }
    if (!draft.voice_id && v) {
      draft.voice_id = String(v.id);
      initial = JSON.stringify({ ...JSON.parse(initial), voice_id: String(v.id) });
    }
  });

  function openEdit(p: Persona) {
    draft = {
      name: p.name,
      tagline: p.tagline,
      greeting: p.greeting,
      system_prompt: p.system_prompt,
      model: p.model,
      temperature: p.temperature,
      expressiveness: p.expressiveness,
      voice_id: String(p.voice_id),
    };
    initial = JSON.stringify(draft);
    errors = {};
    formError = null;
    editing = p;
  }

  function requestClose() {
    if (dirty) confirmDiscard = true;
    else close();
  }
  function close() {
    preview.stop();
    confirmDiscard = false;
    editing = null;
  }

  function validate(): boolean {
    const e: Record<string, string> = {};
    if (!draft.name.trim()) e.name = 'Give this vessel a name.';
    if (!draft.model) e.model = 'Choose a model. Is Ollama running?';
    if (!draft.system_prompt.trim()) e.system_prompt = 'Say who this vessel is in a sentence or two.';
    if (!draft.voice_id) e.voice_id = 'Choose a voice.';
    errors = e;
    return Object.keys(e).length === 0;
  }

  async function save() {
    if (saving || !editing || !validate()) return;
    saving = true;
    formError = null;
    const body = {
      name: draft.name.trim(),
      tagline: draft.tagline.trim(),
      greeting: draft.greeting.trim(),
      system_prompt: draft.system_prompt,
      model: draft.model,
      temperature: Math.round(draft.temperature * 100) / 100,
      expressiveness: Math.round(draft.expressiveness * 100) / 100,
      voice_id: Number(draft.voice_id),
    };
    try {
      const saved =
        editing === 'new'
          ? await unwrap(api.POST('/api/personas', { body }))
          : await unwrap(api.PATCH('/api/personas/{id}', { params: { path: { id: editing.id } }, body }));
      const p = saved as Persona;
      const rest = list.filter((x) => x.id !== p.id);
      personas.set([...rest, p]);
      toasts.success('Vessel saved.');
      initial = JSON.stringify(draft);
      close();
    } catch (e) {
      if (e instanceof ApiError && (e.status === 422 || e.status === 409)) {
        const fe: Record<string, string> = {};
        for (const k of ['name', 'system_prompt', 'model', 'voice_id', 'temperature', 'expressiveness', 'greeting', 'tagline']) {
          const m = e.fieldErrors(k)[0];
          if (m) fe[k] = m;
        }
        if (e.status === 409 && !fe.name && /name/i.test(e.message)) fe.name = e.message;
        errors = fe;
        if (Object.keys(fe).length === 0) formError = e.message;
      } else {
        formError = reason(e);
      }
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!editing || editing === 'new') return;
    const id = editing.id;
    deleting = true;
    try {
      await unwrap(api.DELETE('/api/personas/{id}', { params: { path: { id } } }));
      personas.set(list.filter((x) => x.id !== id));
      confirmDelete = false;
      initial = JSON.stringify(draft);
      close();
      toasts.success('Vessel deleted.');
    } catch (e) {
      confirmDelete = false;
      toasts.error(`Could not delete the vessel. ${reason(e)}`);
    } finally {
      deleting = false;
    }
  }

  function testCall(p: Persona) {
    router.go(`/?persona=${p.id}&call=1`);
  }

  function onkeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's' && editing) {
      e.preventDefault();
      void save();
      return;
    }
    if (!shortcutOk(e) || editing) return;
    if (e.key === 'n') {
      e.preventDefault();
      openNew();
    }
  }

  /** `t` on a focused row: test call (handled before the global theme key). */
  function onTableKey(e: KeyboardEvent) {
    if (e.key !== 't' || e.metaKey || e.ctrlKey || e.altKey) return;
    const tr = (e.target as HTMLElement).closest('tr[data-row]');
    if (!tr) return;
    const id = Number(tr.querySelector<HTMLElement>('[data-id]')?.dataset.id);
    const p = list.find((x) => x.id === id);
    if (p) {
      e.preventDefault();
      testCall(p);
    }
  }

  const modelOptions = $derived(
    modelList.length
      ? [{ value: '', label: 'Choose a model', disabled: true }, ...modelList.map((m) => ({ value: m, label: m }))]
      : [{ value: '', label: 'No models found. Pull one with ollama pull, then reload.' }],
  );
  const voiceOptions = $derived(voiceList.map((v) => ({ value: String(v.id), label: v.kind === 'builtin' ? `${v.name} (built-in)` : v.name })));
  const drawerTitle = $derived(editing === 'new' ? 'New vessel' : editing ? `Edit ${editing.name}` : '');
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-[1100px] flex-col gap-5 px-4 py-6 md:px-6">
  <header class="flex flex-wrap items-end justify-between gap-3">
    <div>
      <h1 class="font-display text-3xl">Personas</h1>
      <p class="mt-1 text-ink-2">Who you talk to. Every prompt, model and voice is yours to read and change.</p>
    </div>
    <Button variant="primary" onclick={openNew} aria-keyshortcuts="n">New vessel <Kbd>n</Kbd></Button>
  </header>

  {#if personas.error && !personas.data}
    <ErrorState title="Could not load vessels." message="The list did not arrive. Try again." retryLabel="Try again" onretry={() => personas.load()} />
  {:else if personas.data && list.length === 0}
    <div class="u-card">
      <EmptyState title="No vessels yet" message="A vessel is a name, a voice and a way of speaking. Make the first one.">
        {#snippet action()}<Button variant="primary" onclick={openNew}>New vessel</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="u-card overflow-x-auto" onkeydown={onTableKey}>
      <Table
        caption="Personas"
        {columns}
        rows={list}
        key={(p) => p.id}
        bind:sort
        loading={personas.loading && !personas.data}
        onrowclick={openEdit}
        selected={editing && editing !== 'new' ? editing.id : null}
      >
        {#snippet row(p)}
          <td class="py-2" data-id={p.id}>
            <span class="flex items-center gap-3">
              <span class="u-orb h-7 w-7 shrink-0" aria-hidden="true"></span>
              <span class="min-w-0">
                <span class="block font-display text-base leading-tight">{p.name}</span>
                <span class="block truncate text-xs text-ink-3">{p.tagline || 'No tagline'}</span>
              </span>
            </span>
          </td>
          <td class="num">{p.model}</td>
          <td>{p.voice_name}</td>
          <td class="r num">{decimal(p.expressiveness, 2)}</td>
          <td class="r whitespace-nowrap">
            <Button
              size="sm"
              variant="ghost"
              tabindex={-1}
              onclick={(e) => {
                e.stopPropagation();
                testCall(p);
              }}>Test call</Button
            >
            <Button
              size="sm"
              variant="ghost"
              tabindex={-1}
              onclick={(e) => {
                e.stopPropagation();
                openEdit(p);
              }}>Edit</Button
            >
          </td>
        {/snippet}
      </Table>
    </div>
    <p class="text-xs text-ink-3">
      <Kbd>Enter</Kbd> opens the focused vessel, <Kbd>t</Kbd> starts a test call, <Kbd>n</Kbd> makes a new one.
    </p>
  {/if}
</div>

<Drawer open={editing != null} title={drawerTitle} onclose={requestClose}>
  <form
    id="persona-form"
    class="flex flex-col gap-4"
    novalidate
    onsubmit={(e) => {
      e.preventDefault();
      void save();
    }}
  >
    <Input label="Name" bind:value={draft.name} error={errors.name} maxlength={60} autocomplete="off" />
    <Input label="Tagline" bind:value={draft.tagline} helper="One line under the name." maxlength={80} autocomplete="off" />
    <Input label="Greeting" bind:value={draft.greeting} helper="What it says first. Leave empty to start by listening." maxlength={300} autocomplete="off" />
    <TextArea label="System prompt" bind:value={draft.system_prompt} rows={10} mono counter maxlength={4000} error={errors.system_prompt} />
    <Select label="Model" bind:value={draft.model} options={modelOptions} error={errors.model} helper={models.error ? 'Could not read the model list.' : undefined} />
    <Range label="Temperature" bind:value={draft.temperature} min={0} max={2} step={0.1} digits={1} helper="Lower is steadier, higher is looser." />
    <div class="flex items-end gap-2">
      <Select class="flex-1" label="Voice" bind:value={draft.voice_id} options={voiceOptions} error={errors.voice_id} />
      <Button
        aria-pressed={preview.playing === Number(draft.voice_id)}
        disabled={!draft.voice_id}
        loading={preview.loading && preview.playing === Number(draft.voice_id)}
        onclick={() => preview.toggle(Number(draft.voice_id), draft.expressiveness).catch((e) => toasts.error(reason(e)))}
        >{preview.playing === Number(draft.voice_id) ? 'Stop' : 'Preview'}</Button
      >
    </div>
    <Range
      label="Expressiveness"
      bind:value={draft.expressiveness}
      min={0}
      max={1}
      step={0.05}
      helper="0.5 is the voice as it is."
      valuetext={(v) => `${Math.round(v * 100)} percent`}
    />
    {#if formError}<p role="alert" class="rounded-sm bg-danger-soft px-3 py-2 text-xs text-danger-ink">{formError}</p>{/if}
  </form>
  {#snippet footer()}
    {#if editing && editing !== 'new'}
      <Button variant="danger" class="mr-auto" onclick={() => (confirmDelete = true)}>Delete</Button>
    {/if}
    <Button variant="ghost" onclick={requestClose}>Cancel</Button>
    <Button variant="primary" type="submit" form="persona-form" loading={saving}>Save <Kbd>Ctrl S</Kbd></Button>
  {/snippet}
</Drawer>

<ConfirmDialog
  open={confirmDiscard}
  title="Discard changes?"
  message="Your edits to this vessel have not been saved."
  cancelLabel="Keep editing"
  confirmLabel="Discard"
  danger
  onconfirm={close}
  oncancel={() => (confirmDiscard = false)}
/>
<ConfirmDialog
  open={confirmDelete}
  title={`Delete ${editing && editing !== 'new' ? editing.name : 'this vessel'}?`}
  message="This removes the persona and its settings. Calls are never stored, so nothing else is affected."
  cancelLabel="Keep"
  confirmLabel="Delete"
  danger
  busy={deleting}
  onconfirm={remove}
  oncancel={() => (confirmDelete = false)}
/>
