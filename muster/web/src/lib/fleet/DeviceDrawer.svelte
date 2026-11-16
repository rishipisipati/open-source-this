<script lang="ts">
  import { onMount } from 'svelte';
  import type { Schemas } from '../api/client';
  import Badge from '../components/Badge.svelte';
  import Button from '../components/Button.svelte';
  import Drawer from '../components/Drawer.svelte';
  import Sparkline from '../components/Sparkline.svelte';
  import StatePanel from '../components/StatePanel.svelte';
  import { age, ago, debounce, osLabel, pct, uptime } from '../format';
  import { router } from '../router.svelte';
  import { live } from '../stores/live.svelte';
  import { ui } from '../stores/ui.svelte';
  import { getDetail, getSamples, thresholdFor } from './cache';

  let { deviceId, onclose, returnFocus = null }: { deviceId: string; onclose: () => void; returnFocus?: HTMLElement | null } = $props();

  let detail = $state<Schemas['DeviceDetail'] | null>(null);
  let series = $state<Schemas['SampleSeries'] | null>(null);
  let error = $state(false);
  let now = $state(Date.now());

  const tile = $derived(live.byId(deviceId));
  const hostname = $derived(tile?.hostname ?? detail?.hostname ?? 'Device');

  async function load(fresh = false) {
    const id = deviceId;
    error = false;
    try {
      const [d, s] = await Promise.all([getDetail(id, fresh), getSamples(id, '24h', 120, fresh)]);
      if (id !== deviceId) return;
      detail = d;
      series = s;
    } catch {
      if (id === deviceId) error = true;
    }
  }
  const refresh = debounce(() => void load(true), 150);

  $effect(() => {
    void deviceId;
    detail = null;
    series = null;
    void load();
  });

  onMount(() => {
    const t = setInterval(() => (now = Date.now()), 1000);
    const off = live.on((e) => {
      if (e.type === 'fleet.delta' && e.devices.some((d) => d.id === deviceId)) refresh();
      else if ((e.type === 'alert.opened' || e.type === 'alert.updated') && e.alert.device_id === deviceId) refresh();
      else if (e.type === 'poll') refresh();
    });
    return () => {
      clearInterval(t);
      off();
    };
  });

  const metrics = [
    { k: 'cpu', l: 'CPU', c: 'cpu' },
    { k: 'mem', l: 'Memory', c: 'mem' },
    { k: 'disk_free', l: 'Disk free', c: 'disk' }
  ] as const;
</script>

<Drawer label="{hostname} details" modal={false} {onclose} {returnFocus}>
  {#snippet header()}
    <span class="mono host" title={hostname}>{hostname}</span>
    {#if tile}<Badge kind={tile.status} />{/if}
  {/snippet}
  {#if error}
    <StatePanel kind="error" compact message="Couldn't load {hostname}. It may have been removed." onretry={() => load(true)} />
  {:else}
    {@const d = tile ?? detail}
    {#if d}
      <p class="meta">
        {detail?.client_name ?? live.clients.find((c) => c.id === d.client_id)?.name ?? ''} · {osLabel[d.os]} {d.role}
        {#if detail} · up {uptime(detail.uptime_seconds)}{/if} · last seen {ago(d.last_seen, now)}
      </p>
      {#if d.tags.length}<p class="tags">{#each d.tags as t (t)}<span class="tag">{t}</span>{/each}</p>{/if}
      <section class="metrics" aria-label="Metrics, last 24 hours">
        {#each metrics as m (m.k)}
          <div class="m">
            <div class="mh"><span class="label">{m.l}</span><span class="mono v">{d.status === 'offline' ? '–' : pct(d[m.k], 1)}</span></div>
            {#if series}
              <Sparkline
                values={series.points.map((p) => p[m.k])}
                color={m.c}
                width={440}
                height={56}
                threshold={thresholdFor(series, m.k)}
                label="{m.l} last 24 hours, now {Math.round(d[m.k])} percent, peak {Math.round(Math.max(0, ...series.points.map((p) => p[m.k])))} percent"
              />
            {:else}
              <div class="skel skel-delay" style="height:56px"></div>
            {/if}
          </div>
        {/each}
      </section>
      <section>
        <h3 class="label sh">Open alerts</h3>
        {#if !detail}
          <div class="skel skel-delay" style="height:28px"></div>
        {:else if !detail.open_alerts.length}
          <p class="empty">No open alerts on this device.</p>
        {:else}
          <ul class="list">
            {#each detail.open_alerts as a (a.id)}
              <li>
                <Badge kind={a.severity} />
                <a class="link" href="/alerts?alert={a.id}">{a.monitor_name}</a>
                <span class="mono dim">{pct(a.last_value, 1)}</span>
                <span class="dim r">{age(a.opened_at, now)}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      <section>
        <h3 class="label sh">Recent runs</h3>
        {#if detail && !detail.recent_runs.length}
          <p class="empty">No scripts have run here yet.</p>
        {:else if detail}
          <ul class="list">
            {#each detail.recent_runs.slice(0, 4) as r (r.run_id)}
              <li>
                <Badge kind={r.status} />
                <a class="link" href="/automation/runs?run={r.run_id}">{r.script_name}</a>
                <span class="dim r">{age(r.started_at, now)}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else}
      <div class="skel skel-delay" style="height:200px"></div>
    {/if}
  {/if}
  {#snippet footer()}
    <Button variant="primary" icon="play" kbd="⇧R" onclick={() => ui.openRun({ deviceIds: [deviceId] })}>Run script</Button>
    <Button icon="external" onclick={() => router.navigate(`/devices/${deviceId}`)}>Open full page</Button>
  {/snippet}
</Drawer>

<style>
  .host { font-weight: 600; font-size: 14px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { color: var(--fg-muted); margin: 0 0 8px; }
  .tags { display: flex; gap: 4px; flex-wrap: wrap; margin: 0 0 12px; }
  .tag { font-size: var(--text-2xs); background: var(--surface-3); color: var(--fg-muted); padding: 1px 6px; border-radius: var(--radius-xs); font-family: var(--font-mono); }
  .metrics { display: flex; flex-direction: column; gap: 14px; margin: 12px 0 20px; }
  .mh { display: flex; justify-content: space-between; margin-bottom: 4px; }
  .v { font-size: 12.5px; }
  section { margin-bottom: 18px; }
  .sh { margin: 0 0 8px; }
  .empty { color: var(--fg-muted); margin: 0; }
  .list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .list li { display: flex; align-items: center; gap: 8px; height: 32px; border-bottom: 1px solid var(--line); }
  .dim { color: var(--fg-subtle-text); font-size: var(--text-xs); }
  .r { margin-left: auto; }
</style>
