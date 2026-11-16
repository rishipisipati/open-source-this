<script lang="ts">
  import { onMount } from 'svelte';
  import { ApiError, api, call, type Schemas } from '../api/client';
  import Badge from '../components/Badge.svelte';
  import Button from '../components/Button.svelte';
  import Drawer from '../components/Drawer.svelte';
  import Input from '../components/Input.svelte';
  import Select from '../components/Select.svelte';
  import StatePanel from '../components/StatePanel.svelte';
  import { duration, metricLabel } from '../format';
  import { live } from '../stores/live.svelte';
  import { toasts } from '../stores/toasts.svelte';

  type M = Schemas['Monitor'];
  type In = Schemas['MonitorInput'];
  let monitors = $state<M[]>([]);
  let interval = $state(30);
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let showSkel = $state(false);
  let editing = $state<{ id: string | null; form: In } | null>(null);
  let errors = $state<Record<string, string>>({});
  let saving = $state(false);
  let returnEl: HTMLElement | null = $state(null);

  async function load() {
    try {
      const r = await call(api.GET('/api/monitors'));
      monitors = r.items;
      interval = r.sample_interval_seconds;
      status = 'ready';
    } catch {
      status = 'error';
    }
  }
  onMount(() => {
    void load();
    void live.loadClients();
    const t = setTimeout(() => (showSkel = true), 150);
    return () => clearTimeout(t);
  });

  function edit(m: M | null, el: HTMLElement | null) {
    returnEl = el;
    errors = {};
    editing = m
      ? {
          id: m.id,
          form: {
            name: m.name, metric: m.metric, comparator: m.comparator, threshold: m.threshold, breach_count: m.breach_count,
            clear_count: m.clear_count, severity: m.severity, scope: m.scope, scope_client_id: m.scope_client_id, scope_tag: m.scope_tag, enabled: m.enabled
          }
        }
      : {
          id: null,
          form: { name: '', metric: 'cpu', comparator: 'gt', threshold: 90, breach_count: 3, clear_count: 5, severity: 'warning', scope: 'all', scope_client_id: null, scope_tag: null, enabled: true }
        };
  }

  async function save() {
    if (!editing || saving) return;
    const f = editing.form;
    errors = {};
    if (!f.name.trim()) errors.name = 'Give the monitor a name.';
    if (!(f.threshold >= 0 && f.threshold <= 100)) errors.threshold = 'Use a percent between 0 and 100.';
    if (!(Number.isInteger(f.breach_count) && f.breach_count >= 1)) errors.breach_count = 'Use a whole number of 1 or more.';
    if (!(Number.isInteger(f.clear_count) && f.clear_count >= 1)) errors.clear_count = 'Use a whole number of 1 or more.';
    if (f.scope === 'client' && !f.scope_client_id) errors.scope_client_id = 'Choose a client.';
    if (f.scope === 'tag' && !f.scope_tag) errors.scope_tag = 'Choose a tag.';
    if (Object.keys(errors).length) return;
    saving = true;
    const body: In = {
      ...f,
      name: f.name.trim(),
      scope_client_id: f.scope === 'client' ? f.scope_client_id : null,
      scope_tag: f.scope === 'tag' ? f.scope_tag : null
    };
    try {
      const m = editing.id
        ? await call(api.PUT('/api/monitors/{monitor_id}', { params: { path: { monitor_id: editing.id } }, body }))
        : await call(api.POST('/api/monitors', { body }));
      const i = monitors.findIndex((x) => x.id === m.id);
      if (i >= 0) monitors[i] = m;
      else monitors = [...monitors, m];
      editing = null;
      toasts.show('Monitor saved');
    } catch (e) {
      if (e instanceof ApiError && e.problem?.errors?.length) for (const fe of e.problem.errors) errors[fe.field] = fe.message;
      else if (e instanceof ApiError && e.code === 'name_taken') errors.name = 'A monitor with this name already exists.';
      else toasts.error("Couldn't save the monitor. The API didn't respond. Try again.");
    } finally {
      saving = false;
    }
  }

  const scopeText = (m: M) =>
    m.scope === 'all' ? 'All devices' : m.scope === 'client' ? (live.clients.find((c) => c.id === m.scope_client_id)?.name ?? 'One client') : `Tag: ${m.scope_tag}`;
  const helperOpen = (n: number) => `Opens after ${n} sample${n === 1 ? '' : 's'} in a row (about ${duration(n * interval)} at ${interval} s check-ins).`;
  const helperClear = (n: number) => `Auto-resolves after ${n} healthy sample${n === 1 ? '' : 's'} (about ${duration(n * interval)}).`;
</script>

{#if status === 'error'}
  <StatePanel kind="error" message="Couldn't load monitors." onretry={load} />
{:else if status === 'loading'}
  {#if showSkel}<div class="skel" style="height: 300px" aria-busy="true" aria-label="Loading monitors"></div>{/if}
{:else}
  <section class="panel" aria-labelledby="mon-h">
    <div class="panel-head">
      <h2 id="mon-h">Monitors</h2>
      <span class="dim small">Devices check in every {interval} s. Alerts open after N breaches and auto-resolve after M healthy samples.</span>
      <Button size="sm" icon="plus" class="ml" onclick={(e) => edit(null, e.currentTarget as HTMLElement)}>New monitor</Button>
    </div>
    {#if !monitors.length}
      <StatePanel message="No monitors. Alerts only open when a monitor matches." />
    {:else}
      <table class="mtable">
        <thead><tr><th>Name</th><th>Metric</th><th>Rule</th><th class="num">N / M</th><th>Severity</th><th>Scope</th><th>Enabled</th><th><span class="sr-only">Actions</span></th></tr></thead>
        <tbody>
          {#each monitors as m (m.id)}
            <tr class:disabled={!m.enabled}>
              <td class="name">{m.name}</td>
              <td>{metricLabel[m.metric]}</td>
              <td class="dim">{m.rule_text}</td>
              <td class="num mono">{m.breach_count} / {m.clear_count}</td>
              <td><Badge kind={m.severity} /></td>
              <td class="dim">{scopeText(m)}</td>
              <td>{m.enabled ? 'Yes' : 'No'}</td>
              <td class="num"><Button size="sm" variant="ghost" icon="edit" aria-label="Edit {m.name}" onclick={(e) => edit(m, e.currentTarget as HTMLElement)}>Edit</Button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </section>
{/if}

{#if editing}
  {@const f = editing.form}
  <Drawer label={editing.id ? `Edit ${f.name}` : 'New monitor'} onclose={() => (editing = null)} returnFocus={returnEl}>
    {#snippet header()}<h2 class="dh">{editing?.id ? 'Edit monitor' : 'New monitor'}</h2>{/snippet}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <form
      id="mon-form"
      class="form"
      onsubmit={(e) => {
        e.preventDefault();
        void save();
      }}
      onkeydown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
          e.preventDefault();
          void save();
        }
      }}
    >
      <Input label="Name" bind:value={f.name} error={errors.name} />
      <div class="r2">
        <Select label="Metric" options={[{ value: 'cpu', label: 'CPU' }, { value: 'mem', label: 'Memory' }, { value: 'disk_free', label: 'Disk free' }]} value={f.metric} onchange={(v) => v && (f.metric = v as In['metric'])} />
        <Select label="Comparator" options={[{ value: 'gt', label: 'Above (>)' }, { value: 'lt', label: 'Below (<)' }]} value={f.comparator} onchange={(v) => v && (f.comparator = v as In['comparator'])} />
      </div>
      <Input label="Threshold (%)" type="number" min="0" max="100" step="0.1" bind:value={f.threshold} error={errors.threshold} />
      <div class="r2">
        <Input label="Open after N breaches" type="number" min="1" step="1" bind:value={f.breach_count} error={errors.breach_count} hint={helperOpen(Number(f.breach_count) || 0)} />
        <Input label="Resolve after M healthy samples" type="number" min="1" step="1" bind:value={f.clear_count} error={errors.clear_count} hint={helperClear(Number(f.clear_count) || 0)} />
      </div>
      <div class="r2">
        <Select label="Severity" options={[{ value: 'critical', label: 'Critical' }, { value: 'warning', label: 'Warning' }, { value: 'info', label: 'Info' }]} value={f.severity} onchange={(v) => v && (f.severity = v as In['severity'])} />
        <Select label="Scope" options={[{ value: 'all', label: 'All devices' }, { value: 'client', label: 'One client' }, { value: 'tag', label: 'Devices with a tag' }]} value={f.scope} onchange={(v) => v && (f.scope = v as In['scope'])} />
      </div>
      {#if f.scope === 'client'}
        <Select label="Client" options={live.clients.map((c) => ({ value: c.id, label: c.name }))} value={f.scope_client_id} allLabel="Choose a client" onchange={(v) => (f.scope_client_id = v)} />
        {#if errors.scope_client_id}<p class="err">{errors.scope_client_id}</p>{/if}
      {:else if f.scope === 'tag'}
        <Select label="Tag" options={live.tags.map((t) => ({ value: t, label: t }))} value={f.scope_tag} allLabel="Choose a tag" onchange={(v) => (f.scope_tag = v)} />
        {#if errors.scope_tag}<p class="err">{errors.scope_tag}</p>{/if}
      {/if}
      <label class="chk"><input type="checkbox" bind:checked={f.enabled} /> Enabled</label>
    </form>
    {#snippet footer()}
      <Button onclick={() => (editing = null)}>Cancel</Button>
      <Button variant="primary" type="submit" form="mon-form" kbd="⌘S" loading={saving}>Save monitor</Button>
    {/snippet}
  </Drawer>
{/if}

<style>
  :global(.ml) { margin-left: auto; }
  .dim { color: var(--fg-muted); }
  .small { font-size: var(--text-xs); }
  .name { font-weight: 500; }
  tr.disabled td { opacity: 0.6; }
  .dh { font-size: var(--text-base); font-weight: 600; margin: 0; }
  .form { display: flex; flex-direction: column; gap: 14px; }
  .r2 { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; align-items: start; }
  .chk { display: inline-flex; gap: 8px; align-items: center; }
  .err { color: var(--crit-fg); font-size: var(--text-xs); margin: -8px 0 0; }
  input[type='checkbox'] { accent-color: var(--accent); }
</style>
