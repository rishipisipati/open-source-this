<script lang="ts">
  import { onMount } from 'svelte';
  import { api, call, type Schemas } from '../api/client';
  import Badge from '../components/Badge.svelte';
  import StatePanel from '../components/StatePanel.svelte';
  import { age, dateTime, debounce, plural } from '../format';
  import { router } from '../router.svelte';
  import { live } from '../stores/live.svelte';

  let runs = $state<Schemas['RunSummary'][]>([]);
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let showSkel = $state(false);
  let detail = $state<Schemas['RunDetail'] | null>(null);
  let detailError = $state(false);
  let outDevice = $state<string | null>(null);
  let output = $state<Schemas['RunOutput'] | null>(null);
  let outError = $state(false);
  let now = $state(Date.now());

  const runId = $derived(router.query.get('run'));

  async function load() {
    try {
      const r = await call(api.GET('/api/runs', { params: { query: { limit: 100 } } }));
      runs = r.items;
      status = 'ready';
      if (!runId && r.items[0]) router.setQuery('run', r.items[0].id);
    } catch {
      if (status !== 'ready') status = 'error';
    }
  }
  async function loadDetail(id: string) {
    detailError = false;
    try {
      const d = await call(api.GET('/api/runs/{run_id}', { params: { path: { run_id: id } } }));
      if (id !== runId) return;
      detail = d;
      if (!outDevice || !d.results.some((r) => r.device_id === outDevice)) {
        const first = d.results.find((r) => r.status === 'failed') ?? d.results[0];
        outDevice = first?.device_id ?? null;
      }
    } catch {
      if (id === runId) detailError = true;
    }
  }
  async function loadOutput(run: string, dev: string) {
    outError = false;
    try {
      const o = await call(api.GET('/api/runs/{run_id}/results/{device_id}', { params: { path: { run_id: run, device_id: dev } } }));
      if (run === runId && dev === outDevice) output = o;
    } catch {
      if (run === runId && dev === outDevice) outError = true;
    }
  }
  const refreshDetail = debounce((id: string) => void loadDetail(id), 150);
  const refreshOutput = debounce((r: string, d: string) => void loadOutput(r, d), 150);
  const refreshList = debounce(() => void load(), 150);

  $effect(() => {
    const id = runId;
    detail = null;
    output = null;
    outDevice = null;
    if (id) void loadDetail(id);
  });
  $effect(() => {
    const r = runId;
    const d = outDevice;
    output = null;
    if (r && d) void loadOutput(r, d);
  });

  onMount(() => {
    void load();
    const sk = setTimeout(() => (showSkel = true), 150);
    const t = setInterval(() => (now = Date.now()), 5000);
    const off = live.on((e) => {
      if (e.type === 'run.result') {
        const i = runs.findIndex((r) => r.id === e.run_id);
        if (i >= 0) {
          runs[i].status_counts = e.status_counts;
        }
        // `finished` comes from the API; refetch rather than derive it here
        refreshList();
        if (e.run_id === runId) {
          refreshDetail(e.run_id);
          if (e.device_id === outDevice) refreshOutput(e.run_id, e.device_id);
        }
      } else if (e.type === 'poll') {
        refreshList();
        if (runId) refreshDetail(runId);
      }
    });
    return () => {
      clearTimeout(sk);
      clearInterval(t);
      off();
    };
  });

  function mix(c: Schemas['RunStatusCounts']) {
    const parts: string[] = [];
    if (c.succeeded) parts.push(`${c.succeeded} succeeded`);
    if (c.running) parts.push(`${c.running} running`);
    if (c.queued) parts.push(`${c.queued} queued`);
    if (c.failed) parts.push(`${c.failed} failed`);
    return parts.join(' · ') || 'No results yet';
  }
  const dur = (ms: number | null) => (ms === null ? '–' : ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`);
</script>

{#if status === 'error'}
  <StatePanel kind="error" message="Couldn't load runs." onretry={load} />
{:else if status === 'loading'}
  {#if showSkel}<div class="skel" style="height: 300px" aria-busy="true" aria-label="Loading runs"></div>{/if}
{:else if !runs.length}
  <StatePanel icon="terminal" message="No runs yet. Pick a script and a few devices.">
    <a class="link" href="/automation/scripts">Open the script library</a>
  </StatePanel>
{:else}
  <div class="cols">
    <section class="panel list" aria-labelledby="runs-h">
      <div class="panel-head"><h2 id="runs-h">Runs</h2></div>
      <div class="scroll-y">
        <table class="mtable">
          <thead><tr><th>Script</th><th class="num">Targets</th><th class="num">Started</th><th>Status</th></tr></thead>
          <tbody>
            {#each runs as r (r.id)}
              <tr class="clickable" class:selected={r.id === runId} onclick={() => router.setQuery('run', r.id)}>
                <td>
                  <a class="rowlink" href="/automation/runs?run={r.id}" aria-current={r.id === runId ? 'true' : undefined} onclick={(e) => { e.preventDefault(); router.setQuery('run', r.id); }}>{r.script_name}</a>
                  <span class="by">by {r.created_by}</span>
                </td>
                <td class="num">{r.target_count}</td>
                <td class="num dim" title={dateTime(r.created_at)}>{age(r.created_at, now)}</td>
                <td class="mix">
                  {#if !r.finished}<span class="live-dot" aria-hidden="true"></span>{/if}
                  <span class:fail={r.status_counts.failed > 0}>{mix(r.status_counts)}</span>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>

    <section class="panel results" aria-labelledby="res-h">
      {#if detailError}
        <StatePanel kind="error" compact message="Couldn't load this run." onretry={() => runId && loadDetail(runId)} />
      {:else if !detail}
        <div class="skel" style="height: 200px; margin: 14px"></div>
      {:else}
        <div class="panel-head">
          <h2 id="res-h">{detail.script_name}</h2>
          <span class="mono lang">{detail.language}</span>
          <span class="summary" role="status" aria-live="polite">{plural(detail.target_count, 'device')} · {mix(detail.status_counts)}</span>
        </div>
        <div class="split">
          <div class="scroll-y rtable">
            <table class="mtable compact">
              <thead><tr><th>Device</th><th>Status</th><th class="num">Exit</th><th class="num">Duration</th></tr></thead>
              <tbody>
                {#each detail.results as r (r.device_id)}
                  <tr class="clickable" class:selected={r.device_id === outDevice} onclick={() => (outDevice = r.device_id)}>
                    <td class="trunc">
                      <button type="button" class="rowbtn mono" aria-pressed={r.device_id === outDevice} title={r.hostname} onclick={(e) => { e.stopPropagation(); outDevice = r.device_id; }}>{r.hostname}</button>
                    </td>
                    <td><Badge kind={r.status} /></td>
                    <td class="num mono" class:failc={r.exit_code !== null && r.exit_code !== 0}>{r.exit_code ?? '–'}</td>
                    <td class="num mono dim">{dur(r.duration_ms)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          <div class="out">
            {#if outError}
              <p class="oerr">Couldn't load output for this device. <button type="button" class="retry" onclick={() => runId && outDevice && loadOutput(runId, outDevice)}>Retry</button></p>
            {:else if output}
              <div class="ohead mono">{output.hostname} · exit {output.exit_code ?? '–'} {#if output.truncated}· truncated{/if}</div>
              <pre class="log mono" role="log" aria-label="Output for {output.hostname}">{output.stdout || (output.status === 'queued' || output.status === 'running' ? `Waiting for ${output.hostname}...` : '(no stdout)')}{#if output.stderr}<span class="stderr">
{output.stderr}</span>{/if}</pre>
            {:else}
              <pre class="log mono" role="log" aria-label="Output">Select a device to see its output.</pre>
            {/if}
          </div>
        </div>
      {/if}
    </section>
  </div>
{/if}

<style>
  .cols { display: grid; grid-template-columns: minmax(340px, 0.9fr) 1.5fr; gap: 16px; flex: 1; min-height: 0; }
  .list, .results { display: flex; flex-direction: column; min-height: 0; }
  .rowlink { color: var(--fg); font-weight: 500; text-decoration: none; }
  .rowlink:hover { text-decoration: underline; }
  .by { color: var(--fg-subtle-text); font-size: var(--text-xs); margin-left: 6px; }
  .dim { color: var(--fg-muted); }
  .mix { font-size: var(--text-xs); color: var(--fg-muted); white-space: normal !important; line-height: 1.3; padding-top: 4px !important; padding-bottom: 4px !important; }
  .fail { color: var(--crit-fg); }
  .live-dot { display: inline-block; width: 6px; height: 6px; border-radius: 50%; background: var(--info); margin-right: 6px; animation: shimmer 1.4s infinite; }
  .lang { font-size: var(--text-2xs); background: var(--surface-3); color: var(--fg-muted); padding: 1px 6px; border-radius: var(--radius-xs); }
  .summary { margin-left: auto; font-size: var(--text-xs); color: var(--fg-muted); }
  .split { display: grid; grid-template-rows: minmax(120px, 1fr) minmax(180px, 1fr); flex: 1; min-height: 0; }
  .rtable { border-bottom: 1px solid var(--line); }
  .rowbtn { all: unset; cursor: pointer; font-size: 12.5px; font-family: var(--font-mono); }
  .rowbtn:focus-visible { outline: 2px solid var(--focus-ring); }
  .failc { color: var(--crit-fg); }
  /* output pane: dark surface in both themes */
  .out { background: var(--term-bg); color: var(--term-fg); display: flex; flex-direction: column; min-height: 0; border-radius: 0 0 var(--radius-md) var(--radius-md); }
  .ohead { font-size: 11px; color: var(--term-muted); padding: 8px 12px; border-bottom: 1px solid var(--term-line); }
  .log { margin: 0; padding: 10px 12px; font-size: 12px; line-height: 18px; overflow: auto; flex: 1; white-space: pre-wrap; color: var(--term-fg); }
  .stderr { color: var(--term-err); }
  .oerr { color: var(--term-err); padding: 12px; margin: 0; }
  .retry { all: unset; cursor: pointer; color: var(--term-link); text-decoration: underline; }
  @media (prefers-reduced-motion: reduce) { .live-dot { animation: none; } }
  @media (max-width: 1100px) { .cols { grid-template-columns: 1fr; } }
</style>
