<script lang="ts">
  import { onMount } from 'svelte';
  import { ApiError, api, call, type Schemas } from '../lib/api/client';
  import Badge from '../lib/components/Badge.svelte';
  import Button from '../lib/components/Button.svelte';
  import LineChart from '../lib/components/LineChart.svelte';
  import StatePanel from '../lib/components/StatePanel.svelte';
  import TopBar from '../lib/components/TopBar.svelte';
  import { thresholdFor } from '../lib/fleet/cache';
  import { age, ago, date, debounce, metricLabel, osLabel, pct, time, timeSec, uptime } from '../lib/format';
  import { pageKeysBlocked } from '../lib/keys';
  import { router } from '../lib/router.svelte';
  import { layers } from '../lib/stores/layers.svelte';
  import { live } from '../lib/stores/live.svelte';
  import { prefs } from '../lib/stores/prefs.svelte';
  import { ui } from '../lib/stores/ui.svelte';

  let { id }: { id: string } = $props();

  type Win = '1h' | '6h' | '24h';
  let detail = $state<Schemas['DeviceDetail'] | null>(null);
  let series = $state<Schemas['SampleSeries'] | null>(null);
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let notFound = $state(false);
  let win = $state<Win>('24h');
  let now = $state(Date.now());
  let showSkel = $state(false);

  const tile = $derived(live.byId(id));
  const hostname = $derived(detail?.hostname ?? tile?.hostname ?? 'this device');

  async function load() {
    try {
      const [d, s] = await Promise.all([
        call(api.GET('/api/devices/{device_id}', { params: { path: { device_id: id } } })),
        call(api.GET('/api/devices/{device_id}/samples', { params: { path: { device_id: id }, query: { window: win, points: win === '1h' ? 120 : 288 } } }))
      ]);
      detail = d;
      series = s;
      status = 'ready';
      prefs.pushRecent({ id, hostname: d.hostname, client: d.client_name });
    } catch (e) {
      notFound = e instanceof ApiError && e.status === 404;
      if (status !== 'ready') status = 'error';
    }
  }
  const refresh = debounce(() => void load(), 150);

  onMount(() => {
    void load();
    const sk = setTimeout(() => (showSkel = true), 150);
    const t = setInterval(() => (now = Date.now()), 1000);
    const off = live.on((e) => {
      if (e.type === 'fleet.delta' && e.devices.some((d) => d.id === id)) refresh();
      else if ((e.type === 'alert.opened' || e.type === 'alert.updated') && e.alert.device_id === id) refresh();
      else if (e.type === 'run.result' && e.device_id === id) refresh();
      else if (e.type === 'poll') refresh();
    });
    return () => {
      clearTimeout(sk);
      clearInterval(t);
      off();
    };
  });

  function setWin(w: Win) {
    win = w;
    void load();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && !layers.any && !e.defaultPrevented) {
      router.back('/');
      return;
    }
    if (pageKeysBlocked(e)) return;
    if (e.key === 'r') {
      e.preventDefault();
      ui.openRun({ deviceIds: [id] });
    }
  }

  const live_ = $derived(tile ?? detail);
  const metrics = [
    { k: 'cpu', c: 'cpu' },
    { k: 'mem', c: 'mem' },
    { k: 'disk_free', c: 'disk' }
  ] as const;
  function summary(k: 'cpu' | 'mem' | 'disk_free') {
    const vals = series?.points.map((p) => p[k]) ?? [];
    if (!vals.length) return `${metricLabel[k]}, no samples in this window`;
    const peak = k === 'disk_free' ? Math.min(...vals) : Math.max(...vals);
    return `${metricLabel[k]} last ${win}, now ${Math.round(vals[vals.length - 1])} percent, ${k === 'disk_free' ? 'lowest' : 'peak'} ${Math.round(peak)} percent`;
  }
</script>

<svelte:window onkeydown={onKey} />

<TopBar title="Device">
  <a class="crumb link" href="/">Fleet</a>
  <span class="sep" aria-hidden="true">/</span>
  <span class="mono crumbh">{hostname}</span>
</TopBar>

<main class="page">
  <div class="inner">
    {#if status === 'error'}
      <StatePanel kind="error" message="Couldn't load {hostname}. {notFound ? 'It may have been removed.' : "The API didn't respond."}" onretry={notFound ? undefined : load}>
        <a class="link" href="/">Back to Fleet</a>
      </StatePanel>
    {:else if status === 'loading' || !detail || !live_}
      {#if showSkel}
        <div aria-busy="true" aria-label="Loading device">
          <div class="skel" style="height: 64px; margin-bottom: 20px"></div>
          <div class="charts">{#each [0, 1, 2] as i (i)}<div class="skel" style="height: 170px"></div>{/each}</div>
        </div>
      {/if}
    {:else}
      {@const d = live_}
      <header class="dh">
        <div class="t">
          <h2 class="mono">{d.hostname}</h2>
          <Badge kind={d.status} />
          {#if d.open_alert_count}<Badge kind={d.worst_severity ?? 'warning'} label="{d.open_alert_count} open alert{d.open_alert_count === 1 ? '' : 's'}" />{/if}
        </div>
        <dl class="facts">
          <div><dt class="label">Client</dt><dd>{detail.client_name}</dd></div>
          <div><dt class="label">OS</dt><dd>{osLabel[d.os]}</dd></div>
          <div><dt class="label">Role</dt><dd>{d.role}</dd></div>
          <div><dt class="label">Last seen</dt><dd title={d.last_seen ?? ''}>{ago(d.last_seen, now)}</dd></div>
          <div><dt class="label">Uptime</dt><dd>{uptime(detail.uptime_seconds)}</dd></div>
          <div><dt class="label">Agent</dt><dd class="mono">{detail.agent_version}</dd></div>
          {#if d.tags.length}<div><dt class="label">Tags</dt><dd class="tags">{#each d.tags as t (t)}<span class="tag">{t}</span>{/each}</dd></div>{/if}
        </dl>
        <Button variant="primary" icon="play" kbd="r" onclick={() => ui.openRun({ deviceIds: [id] })}>Run script</Button>
      </header>

      {#if d.status === 'offline'}
        <p class="offline" role="status">Offline since {time(d.last_seen)} (last check-in {timeSec(d.last_seen)})</p>
      {/if}

      <section class="panel cp" aria-labelledby="ch-h">
        <div class="panel-head">
          <h3 id="ch-h">Metrics</h3>
          <div class="seg" role="radiogroup" aria-label="Chart window">
            {#each ['1h', '6h', '24h'] as w (w)}
              <button type="button" role="radio" aria-checked={win === w} onclick={() => setWin(w as Win)}>{w}</button>
            {/each}
          </div>
        </div>
        <div class="charts">
          {#each metrics as m (m.k)}
            <LineChart
              title="{metricLabel[m.k]} · now {d.status === 'offline' ? '–' : pct(d[m.k], 1)}"
              points={(series?.points ?? []).map((p) => ({ ts: p.ts, value: p[m.k] }))}
              color={m.c}
              threshold={thresholdFor(series, m.k)}
              label={summary(m.k)}
            />
          {/each}
        </div>
      </section>

      <div class="two">
        <section class="panel" aria-labelledby="al-h">
          <div class="panel-head"><h3 id="al-h">Open alerts</h3></div>
          {#if !detail.open_alerts.length}
            <p class="empty">No open alerts on this device.</p>
          {:else}
            <table class="mtable">
              <thead><tr><th>Severity</th><th>Monitor</th><th class="num">Value</th><th class="num">Age</th><th>State</th></tr></thead>
              <tbody>
                {#each detail.open_alerts as a (a.id)}
                  <tr>
                    <td><Badge kind={a.severity} /></td>
                    <td><a class="link" href="/alerts?alert={a.id}">{a.monitor_name}</a></td>
                    <td class="num mono">{pct(a.last_value, 1)}</td>
                    <td class="num">{age(a.opened_at, now)}</td>
                    <td><Badge kind={a.state} /></td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </section>
        <section class="panel" aria-labelledby="rr-h">
          <div class="panel-head"><h3 id="rr-h">Recent runs</h3></div>
          {#if !detail.recent_runs.length}
            <p class="empty">No scripts have run here yet. <button type="button" class="linkbtn" onclick={() => ui.openRun({ deviceIds: [id] })}>Run one</button></p>
          {:else}
            <table class="mtable">
              <thead><tr><th>Script</th><th>Status</th><th class="num">Exit</th><th class="num">Started</th></tr></thead>
              <tbody>
                {#each detail.recent_runs as r (r.run_id)}
                  <tr>
                    <td><a class="link" href="/automation/runs?run={r.run_id}">{r.script_name}</a></td>
                    <td><Badge kind={r.status} /></td>
                    <td class="num mono">{r.exit_code ?? '–'}</td>
                    <td class="num">{age(r.started_at, now)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </section>
      </div>

      <section class="panel" aria-labelledby="pp-h">
        <div class="panel-head"><h3 id="pp-h">Pending patches</h3></div>
        {#if !detail.pending_patches.length}
          <p class="empty">No pending patches. This device is up to date.</p>
        {:else}
          <table class="mtable">
            <thead><tr><th>ID</th><th>Title</th><th>Severity</th><th class="num">Released</th></tr></thead>
            <tbody>
              {#each detail.pending_patches as p (p.id)}
                <tr>
                  <td class="mono">{p.kb}</td>
                  <td title={p.title}>{p.title}</td>
                  <td><Badge kind={p.severity} /></td>
                  <td class="num">{date(p.released_at)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </section>
    {/if}
  </div>
</main>

<style>
  .page { flex: 1; overflow-y: auto; min-height: 0; }
  .inner { max-width: 1280px; margin: 0 auto; padding: 20px; display: flex; flex-direction: column; gap: 16px; }
  .crumb { font-size: var(--text-sm); }
  .sep { color: var(--fg-subtle-text); }
  .crumbh { font-size: 12.5px; color: var(--fg-muted); }
  .dh { display: flex; align-items: flex-start; gap: 24px; flex-wrap: wrap; }
  .t { display: flex; align-items: center; gap: 10px; width: 100%; }
  h2 { font-size: var(--text-xl); font-weight: 600; margin: 0; }
  .facts { display: flex; gap: 28px; flex-wrap: wrap; margin: 0; flex: 1; }
  .facts dd { margin: 2px 0 0; }
  .tags { display: flex; gap: 4px; }
  .tag { font-size: var(--text-2xs); background: var(--surface-3); color: var(--fg-muted); padding: 1px 6px; border-radius: var(--radius-xs); font-family: var(--font-mono); }
  .offline { margin: 0; padding: 8px 12px; background: var(--offline-soft); color: var(--offline-fg); border-radius: var(--radius-sm); font-weight: 500; }
  .cp .charts { padding: 14px; }
  .charts { display: grid; grid-template-columns: repeat(3, 1fr); gap: 20px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; }
  .empty { padding: 14px; margin: 0; color: var(--fg-muted); }
  .linkbtn { all: unset; cursor: pointer; color: var(--accent); }
  .linkbtn:hover { text-decoration: underline; }
  .linkbtn:focus-visible { outline: 2px solid var(--focus-ring); }
  .seg { margin-left: auto; display: inline-flex; border: 1px solid var(--line-strong); border-radius: var(--radius-sm); overflow: hidden; height: 24px; }
  .seg button { all: unset; cursor: pointer; padding: 0 8px; font-size: var(--text-xs); color: var(--fg-muted); line-height: 22px; }
  .seg button[aria-checked='true'] { background: var(--surface-2); color: var(--fg); font-weight: 500; }
  .seg button:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  @media (max-width: 1100px) { .charts, .two { grid-template-columns: 1fr; } }
</style>
