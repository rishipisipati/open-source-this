<script lang="ts">
  import type { Schemas } from '../api/client';
  import Badge from '../components/Badge.svelte';
  import Sparkline from '../components/Sparkline.svelte';
  import { ago, osLabel, pct } from '../format';
  import { live } from '../stores/live.svelte';
  import { getDetail, getSamples, thresholdFor } from './cache';

  let { deviceId, anchor, id }: { deviceId: string; anchor: HTMLElement; id: string } = $props();

  let card: HTMLDivElement | null = $state(null);
  let pos = $state({ x: -9999, y: -9999 });
  let series = $state<Schemas['SampleSeries'] | null>(null);
  let detail = $state<Schemas['DeviceDetail'] | null>(null);
  let now = $state(Date.now());

  const d = $derived(live.byId(deviceId));
  const client = $derived(live.clients.find((c) => c.id === d?.client_id)?.name ?? '');

  $effect(() => {
    const target = deviceId;
    series = null;
    detail = null;
    getSamples(target, '6h', 96).then((s) => target === deviceId && (series = s)).catch(() => {});
    if ((live.byId(target)?.open_alert_count ?? 0) > 0)
      getDetail(target).then((x) => target === deviceId && (detail = x)).catch(() => {});
  });

  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  // anchor to the tile, flip at viewport edges
  $effect(() => {
    void deviceId;
    if (!card) return;
    const r = anchor.getBoundingClientRect();
    const cw = card.offsetWidth;
    const ch = card.offsetHeight;
    let x = r.left;
    let y = r.bottom + 8;
    if (x + cw > window.innerWidth - 8) x = Math.max(8, r.right - cw);
    if (y + ch > window.innerHeight - 8) y = Math.max(8, r.top - ch - 8);
    pos = { x, y };
  });

  const vals = (k: 'cpu' | 'mem' | 'disk_free') => series?.points.map((p) => p[k]) ?? [];
</script>

{#if d}
  <div bind:this={card} {id} class="card" role="tooltip" style="left: {pos.x}px; top: {pos.y}px">
    <div class="top">
      <span class="mono host">{d.hostname}</span>
      <Badge kind={d.worst_severity && d.open_alert_count ? d.worst_severity : d.status} />
    </div>
    <p class="sub">{client} · {osLabel[d.os]} {d.role}</p>
    <div class="metrics">
      {#each [{ k: 'cpu', l: 'CPU', c: 'cpu', v: d.cpu }, { k: 'mem', l: 'MEM', c: 'mem', v: d.mem }, { k: 'disk_free', l: 'DISK FREE', c: 'disk', v: d.disk_free }] as m (m.k)}
        <div class="mrow">
          <span class="label">{m.l}</span>
          <Sparkline
            values={vals(m.k as 'cpu')}
            color={m.c as 'cpu'}
            threshold={thresholdFor(series, m.k as 'cpu')}
            label="{m.l} last 6 hours, now {Math.round(m.v)} percent"
          />
          <span class="mono val">{d.status === 'offline' ? '–' : pct(m.v)}</span>
        </div>
      {/each}
    </div>
    {#if detail?.open_alerts.length}
      <div class="alerts">
        {#each detail.open_alerts.slice(0, 3) as a (a.id)}
          <div class="al"><Badge kind={a.severity} /> <span>{a.monitor_name}</span></div>
        {/each}
      </div>
    {:else if d.open_alert_count}
      <p class="sub">{d.open_alert_count} open alert{d.open_alert_count === 1 ? '' : 's'}</p>
    {/if}
    <p class="foot">Last seen {ago(d.last_seen, now)} · Enter to open</p>
  </div>
{/if}

<style>
  .card { position: fixed; z-index: var(--z-drawer); width: 268px; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2); padding: 12px; pointer-events: none; animation: fade-in var(--duration-fast); }
  .top { display: flex; align-items: center; gap: 8px; }
  .host { font-weight: 600; font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { color: var(--fg-muted); font-size: var(--text-xs); margin: 4px 0 0; }
  .metrics { display: flex; flex-direction: column; gap: 4px; margin: 10px 0; }
  .mrow { display: grid; grid-template-columns: 66px 96px 1fr; align-items: center; gap: 8px; }
  .val { text-align: right; font-size: 12px; }
  .mrow .label { white-space: nowrap; letter-spacing: 0.03em; }
  .alerts { border-top: 1px solid var(--line); padding-top: 8px; display: flex; flex-direction: column; gap: 4px; }
  .al { display: flex; align-items: center; gap: 6px; font-size: var(--text-xs); }
  .foot { color: var(--fg-subtle-text); font-size: var(--text-xs); margin: 8px 0 0; }
</style>
