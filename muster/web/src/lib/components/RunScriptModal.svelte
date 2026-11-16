<script lang="ts">
  import { onMount } from 'svelte';
  import { api, call, ApiError, type Schemas } from '../api/client';
  import { debounce, plural } from '../format';
  import { router } from '../router.svelte';
  import { live } from '../stores/live.svelte';
  import { toasts } from '../stores/toasts.svelte';
  import Button from './Button.svelte';
  import Input from './Input.svelte';
  import Modal from './Modal.svelte';
  import Select from './Select.svelte';

  let {
    onclose,
    deviceIds = null,
    scriptId = null
  }: {
    onclose: () => void;
    /** fixed target devices (Fleet selection, Device page, palette) */
    deviceIds?: string[] | null;
    /** fixed script (Automation "Run...") */
    scriptId?: string | null;
  } = $props();

  let scripts = $state<Schemas['Script'][]>([]);
  // svelte-ignore state_referenced_locally
  let chosenScript = $state<string | null>(scriptId);
  // svelte-ignore state_referenced_locally
  let selected = $state<string[]>(deviceIds ? [...deviceIds] : []);
  let clientId = $state<string | null>(null);
  let tag = $state<string | null>(null);
  let q = $state('');
  let devices = $state<Schemas['DeviceTile'][]>([]);
  let total = $state(0);
  let loading = $state(false);
  let loadError = $state<string | null>(null);
  let submitting = $state(false);
  let error = $state<string | null>(null);

  const pickDevices = $derived(!deviceIds);
  const script = $derived(scripts.find((s) => s.id === chosenScript) ?? null);
  const clientName = $derived(live.clients.find((c) => c.id === clientId)?.name ?? null);

  onMount(() => {
    if (!scriptId) {
      call(api.GET('/api/scripts'))
        .then((r) => {
          scripts = r.items;
          if (!chosenScript && r.items[0]) chosenScript = r.items[0].id;
        })
        .catch(() => (error = "Couldn't load scripts. Close this dialog and retry."));
    } else {
      call(api.GET('/api/scripts')).then((r) => (scripts = r.items)).catch(() => {});
    }
    if (pickDevices) void loadDevices();
    void live.loadClients();
  });

  async function loadDevices() {
    loading = true;
    loadError = null;
    try {
      const r = await call(
        api.GET('/api/devices', {
          params: { query: { client_id: clientId ?? undefined, tag: tag ?? undefined, q: q || undefined, limit: 500 } }
        })
      );
      devices = r.items;
      total = r.total;
    } catch {
      loadError = "Couldn't load devices. Retry.";
    } finally {
      loading = false;
    }
  }
  const reload = debounce(() => void loadDevices(), 150);

  function toggle(id: string) {
    selected = selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id];
  }
  const allVisibleSelected = $derived(devices.length > 0 && devices.every((d) => selected.includes(d.id)));
  function selectAll() {
    const ids = devices.map((d) => d.id);
    selected = allVisibleSelected ? selected.filter((x) => !ids.includes(x)) : Array.from(new Set([...selected, ...ids]));
  }

  async function run() {
    if (!chosenScript || !selected.length || submitting) return;
    submitting = true;
    error = null;
    try {
      const r = await call(api.POST('/api/runs', { body: { script_id: chosenScript, device_ids: selected.slice(0, 500) } }));
      toasts.show(`Run started on ${plural(r.target_count, 'device')}`, {
        action: { label: 'View', run: () => router.navigate(`/automation/runs?run=${r.id}`) }
      });
      onclose();
    } catch (e) {
      error = e instanceof ApiError && e.status === 422 ? (e.problem?.errors?.[0]?.message ?? e.message) : "Couldn't start the run. The API didn't accept it. Try again.";
    } finally {
      submitting = false;
    }
  }
</script>

<Modal title={script ? `Run ${script.name}` : 'Run script'} {onclose} width={560} initialFocus={scriptId ? 'input' : '.trigger'}>
  <div
    class="body"
    role="presentation"
    onkeydown={(e) => {
      if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
        e.preventDefault();
        void run();
      }
    }}
  >
    {#if !scriptId}
      <Select
        label="Script"
        options={scripts.map((s) => ({ value: s.id, label: s.name, hint: s.language }))}
        bind:value={chosenScript}
        allLabel="Choose a script"
      />
    {/if}
    {#if script}<p class="desc">{script.description}</p>{/if}

    {#if pickDevices}
      <div class="filters">
        <Select label="Client" options={live.clients.map((c) => ({ value: c.id, label: c.name }))} bind:value={clientId} allLabel="All clients" onchange={() => reload()} />
        <Select label="Tag" options={live.tags.map((t) => ({ value: t, label: t }))} bind:value={tag} allLabel="Any tag" onchange={() => reload()} />
        <Input label="Search" placeholder="Hostname" bind:value={q} oninput={() => reload()} />
      </div>
      <div class="listhead">
        <label class="chk">
          <input type="checkbox" checked={allVisibleSelected} onchange={selectAll} disabled={!devices.length} />
          Select all {total}{clientName ? ` in ${clientName}` : ''}{tag ? ` tagged ${tag}` : ''}
        </label>
        <span class="muted">{selected.length} selected</span>
      </div>
      <div class="list" aria-busy={loading}>
        {#if loadError}
          <p class="err">{loadError} <Button size="sm" onclick={loadDevices}>Retry</Button></p>
        {:else if !loading && !devices.length}
          <p class="muted pad">No devices match these filters.</p>
        {:else}
          {#each devices as d (d.id)}
            <label class="row">
              <input type="checkbox" checked={selected.includes(d.id)} onchange={() => toggle(d.id)} />
              <span class="mono host">{d.hostname}</span>
              <span class="muted small">{live.clients.find((c) => c.id === d.client_id)?.name ?? ''}</span>
              <span class="st st-{d.status}">{d.status}</span>
            </label>
          {/each}
        {/if}
      </div>
    {:else}
      <p class="muted">Targets: {plural(selected.length, 'device')} chosen{selected.length <= 6 ? `: ${selected.map((id) => live.byId(id)?.hostname ?? id.slice(0, 8)).join(', ')}` : ''}.</p>
    {/if}

    <p class="preview" aria-live="polite">Will run on {plural(selected.length, 'device')}.</p>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
  </div>
  {#snippet footer()}
    <Button onclick={onclose}>Cancel</Button>
    <Button variant="primary" icon="play" kbd="⌘↵" loading={submitting} disabled={!chosenScript || !selected.length} onclick={run}>
      Run on {plural(selected.length, 'device')}
    </Button>
  {/snippet}
</Modal>

<style>
  .body { display: flex; flex-direction: column; gap: 12px; color: var(--fg); }
  .desc { margin: 0; color: var(--fg-muted); }
  .filters { display: grid; grid-template-columns: 1fr 1fr 1.2fr; gap: 8px; align-items: end; }
  .listhead { display: flex; align-items: center; justify-content: space-between; }
  .chk { display: inline-flex; gap: 8px; align-items: center; font-weight: 500; }
  .list { border: 1px solid var(--line); border-radius: var(--radius-sm); max-height: 240px; overflow-y: auto; }
  .row { display: flex; align-items: center; gap: 10px; height: 30px; padding: 0 10px; border-bottom: 1px solid var(--line); cursor: pointer; }
  .row:last-child { border-bottom: 0; }
  .row:hover { background: var(--surface-2); }
  .host { font-size: 12px; }
  .small { font-size: var(--text-xs); }
  .st { margin-left: auto; font-size: var(--text-xs); color: var(--fg-subtle-text); }
  .st-offline { color: var(--offline-fg); }
  .st-degraded { color: var(--warn-fg); }
  .muted { color: var(--fg-muted); margin: 0; }
  .pad { padding: 12px; }
  .preview { margin: 0; font-weight: 500; }
  .err { color: var(--crit-fg); margin: 0; padding: 8px; }
  input[type='checkbox'] { accent-color: var(--accent); width: 14px; height: 14px; }
</style>
