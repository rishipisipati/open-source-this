<script lang="ts">
  import { onMount } from 'svelte';
  import { ApiError, api, call, type Schemas } from '../api/client';
  import Button from '../components/Button.svelte';
  import Input from '../components/Input.svelte';
  import Select from '../components/Select.svelte';
  import StatePanel from '../components/StatePanel.svelte';
  import { age } from '../format';
  import { pageKeysBlocked } from '../keys';
  import { layers } from '../stores/layers.svelte';
  import { toasts } from '../stores/toasts.svelte';
  import { ui } from '../stores/ui.svelte';
  import CodeEditor from './CodeEditor.svelte';

  type Lang = Schemas['ScriptInput']['language'];
  let scripts = $state<Schemas['Script'][]>([]);
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let showSkel = $state(false);
  let selId = $state<string | null>(null);
  let creating = $state(false);
  let form = $state<Schemas['ScriptInput']>({ name: '', language: 'powershell', description: '', body: '' });
  let errors = $state<Record<string, string>>({});
  let saving = $state(false);
  let nameEl: HTMLInputElement | null = $state(null);

  const current = $derived(scripts.find((s) => s.id === selId) ?? null);
  const dirty = $derived(
    creating ? !!(form.name || form.body) : !!current && (current.name !== form.name || current.language !== form.language || current.description !== form.description || current.body !== form.body)
  );

  async function load() {
    try {
      const r = await call(api.GET('/api/scripts'));
      scripts = r.items;
      status = 'ready';
      if (!selId && !creating && r.items[0]) pick(r.items[0]);
    } catch {
      status = 'error';
    }
  }
  function pick(s: Schemas['Script']) {
    creating = false;
    selId = s.id;
    form = { name: s.name, language: s.language, description: s.description, body: s.body };
    errors = {};
  }
  function newScript() {
    creating = true;
    selId = null;
    form = { name: '', language: 'powershell', description: '', body: '' };
    errors = {};
    queueMicrotask(() => nameEl?.focus());
  }

  async function save() {
    if (saving) return;
    errors = {};
    if (!form.name.trim()) errors.name = 'Give the script a name.';
    if (!form.body.trim()) errors.body = 'The script body is empty.';
    if (Object.keys(errors).length) return;
    saving = true;
    try {
      const body = { ...form, name: form.name.trim() };
      const s = creating
        ? await call(api.POST('/api/scripts', { body }))
        : await call(api.PUT('/api/scripts/{script_id}', { params: { path: { script_id: selId! } }, body }));
      const i = scripts.findIndex((x) => x.id === s.id);
      if (i >= 0) scripts[i] = s;
      else scripts = [...scripts, s];
      pick(s);
      toasts.show(`Saved ${s.name}`);
    } catch (e) {
      if (e instanceof ApiError && e.code === 'name_taken') errors.name = 'A script with this name already exists. Pick another name.';
      else if (e instanceof ApiError && e.problem?.errors?.length) for (const fe of e.problem.errors) errors[fe.field] = fe.message;
      else toasts.error("Couldn't save the script. The API didn't respond. Try again.");
    } finally {
      saving = false;
    }
  }

  function run() {
    if (!selId) return;
    ui.openRun({ scriptId: selId });
  }

  onMount(() => {
    void load();
    const t = setTimeout(() => (showSkel = true), 150);
    return () => clearTimeout(t);
  });

  function onKey(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's' && !layers.modalOpen) {
      e.preventDefault();
      void save();
      return;
    }
    if ((e.metaKey || e.ctrlKey) && e.key === 'Enter' && !layers.modalOpen) {
      e.preventDefault();
      run();
      return;
    }
    if (pageKeysBlocked(e)) return;
    if (e.key === 'n') {
      e.preventDefault();
      newScript();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if status === 'error'}
  <StatePanel kind="error" message="Couldn't load scripts." onretry={load} />
{:else if status === 'loading'}
  {#if showSkel}<div class="cols" aria-busy="true" aria-label="Loading scripts"><div class="skel" style="height: 300px"></div><div class="skel" style="height: 400px"></div></div>{/if}
{:else}
  <div class="cols">
    <section class="panel lib" aria-labelledby="lib-h">
      <div class="panel-head">
        <h2 id="lib-h">Library</h2>
        <Button size="sm" icon="plus" kbd="n" onclick={newScript} class="ml">New script</Button>
      </div>
      {#if !scripts.length && !creating}
        <StatePanel message="No scripts yet.">
          <Button size="sm" variant="primary" onclick={newScript}>Create your first script</Button>
        </StatePanel>
      {:else}
        <div class="scroll-y tbl">
          <table class="mtable">
            <thead><tr><th>Name</th><th>Language</th><th>Description</th></tr></thead>
            <tbody>
              {#each scripts as s (s.id)}
                <tr class="clickable" class:selected={s.id === selId}>
                  <td><button type="button" class="rowbtn" aria-current={s.id === selId ? 'true' : undefined} onclick={() => pick(s)}>{s.name}</button></td>
                  <td><span class="lang mono">{s.language}</span></td>
                  <td class="trunc dim" title={s.description}>{s.description}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>

    <section class="panel editor" aria-label={creating ? 'New script' : (current?.name ?? 'Script editor')}>
      {#if creating || current}
        <div class="panel-head">
          <h2>{creating ? 'New script' : current?.name}</h2>
          {#if current && !creating}<span class="dim small">updated {age(current.updated_at)} ago</span>{/if}
          {#if dirty}<span class="dirty">Unsaved changes</span>{/if}
          <div class="ml acts">
            <Button size="sm" icon="save" kbd="⌘S" loading={saving} onclick={save}>Save</Button>
            <Button size="sm" variant="primary" icon="play" kbd="⌘↵" disabled={creating || !selId} onclick={run}>Run...</Button>
          </div>
        </div>
        <div class="form">
          <div class="row3">
            <Input label="Name" bind:value={form.name} bind:el={nameEl} error={errors.name} />
            <Select
              label="Language"
              options={[{ value: 'powershell' as Lang, label: 'PowerShell' }, { value: 'bash' as Lang, label: 'Bash' }]}
              value={form.language}
              onchange={(v) => v && (form.language = v)}
            />
          </div>
          <Input label="Description" bind:value={form.description} error={errors.description} />
          <div class="bodyf">
            <span class="flabel">Body <span class="lang mono">{form.language}</span></span>
            <CodeEditor bind:value={form.body} label="Script body" />
            {#if errors.body}<p class="err">{errors.body}</p>{/if}
          </div>
        </div>
      {:else}
        <StatePanel message="Pick a script from the library, or create one with n." />
      {/if}
    </section>
  </div>
{/if}

<style>
  .cols { display: grid; grid-template-columns: minmax(320px, 0.9fr) 1.4fr; gap: 16px; min-height: 0; flex: 1; }
  .lib, .editor { display: flex; flex-direction: column; min-height: 0; }
  .tbl { flex: 1; }
  :global(.ml) { margin-left: auto; }
  .acts { display: flex; gap: 6px; }
  .rowbtn { all: unset; cursor: pointer; font-weight: 500; }
  .rowbtn:focus-visible { outline: 2px solid var(--focus-ring); border-radius: 2px; }
  .lang { font-size: var(--text-2xs); background: var(--surface-3); color: var(--fg-muted); padding: 1px 6px; border-radius: var(--radius-xs); }
  .dim { color: var(--fg-muted); }
  .small { font-size: var(--text-xs); }
  .dirty { font-size: var(--text-xs); color: var(--warn-fg); }
  .form { padding: 14px; display: flex; flex-direction: column; gap: 12px; flex: 1; min-height: 0; }
  .row3 { display: grid; grid-template-columns: 1fr 180px; gap: 10px; }
  .bodyf { display: flex; flex-direction: column; gap: 4px; flex: 1; min-height: 0; }
  .flabel { font-size: var(--text-xs); font-weight: 500; color: var(--fg-muted); display: flex; gap: 6px; align-items: center; }
  .err { color: var(--crit-fg); font-size: var(--text-xs); margin: 0; }
  @media (max-width: 1100px) { .cols { grid-template-columns: 1fr; } }
</style>
