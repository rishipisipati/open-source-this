<script lang="ts">
  import { onMount } from 'svelte';
  import { api, call, type Schemas } from '../lib/api/client';
  import Badge from '../lib/components/Badge.svelte';
  import Button from '../lib/components/Button.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Select from '../lib/components/Select.svelte';
  import StatePanel from '../lib/components/StatePanel.svelte';
  import TopBar from '../lib/components/TopBar.svelte';
  import DeviceDrawer from '../lib/fleet/DeviceDrawer.svelte';
  import FleetGrid, { type Section } from '../lib/fleet/FleetGrid.svelte';
  import HoverCard from '../lib/fleet/HoverCard.svelte';
  import { age, ago, debounce, pct, plural } from '../lib/format';
  import { pageKeysBlocked } from '../lib/keys';
  import { router } from '../lib/router.svelte';
  import { live } from '../lib/stores/live.svelte';
  import { prefs, type Density } from '../lib/stores/prefs.svelte';
  import { ui } from '../lib/stores/ui.svelte';

  type Status = Schemas['DeviceStatus'];
  let fClients = $state<string[]>([]);
  let fOs = $state<Schemas['Os'][]>([]);
  let fStatus = $state<Status[]>([]);
  let fTags = $state<string[]>([]);
  let fAlerts = $state(false);
  let qInput = $state('');
  let q = $state('');
  let selected = $state(new Set<string>());
  let hover = $state<{ id: string; el: HTMLElement } | null>(null);
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;
  let drawerReturn: HTMLElement | null = $state(null);
  let filterEl: HTMLInputElement | null = $state(null);
  let now = $state(Date.now());
  let alerts = $state<Schemas['AlertSummary'][] | null>(null);
  let alertsTotal = $state(0);
  let alertsError = $state(false);
  let showSkeleton = $state(false);

  const drawerId = $derived(router.query.get('device'));
  const setQ = debounce((v: string) => (q = v.trim().toLowerCase()), 150);

  const filtered = $derived.by(() => {
    return live.devices.filter(
      (d) =>
        (!fClients.length || fClients.includes(d.client_id)) &&
        (!fOs.length || fOs.includes(d.os)) &&
        (!fStatus.length || fStatus.includes(d.status)) &&
        (!fTags.length || d.tags.some((t) => fTags.includes(t))) &&
        (!fAlerts || d.open_alert_count > 0) &&
        (!q || d.hostname.toLowerCase().includes(q))
    );
  });
  const anyFilter = $derived(fClients.length + fOs.length + fStatus.length + fTags.length > 0 || fAlerts || !!q);

  // sort: sections by API worst_health then name; tiles by API health (offline last-but-visible), then hostname
  const sections = $derived.by<Section[]>(() => {
    const by = new Map<string, Schemas['DeviceTile'][]>();
    for (const d of filtered) {
      const list = by.get(d.client_id);
      if (list) list.push(d);
      else by.set(d.client_id, [d]);
    }
    const rank = (d: Schemas['DeviceTile']) => (d.status === 'offline' ? 3.5 : d.health) + (d.open_alert_count ? 0.25 : 0);
    const out: (Section & { worst: number })[] = [];
    for (const [id, tiles] of by) {
      const c = live.clients.find((x) => x.id === id);
      tiles.sort((a, b) => rank(b) - rank(a) || a.hostname.localeCompare(b.hostname));
      out.push({
        id,
        name: c?.name ?? 'Unknown client',
        total: c?.device_count ?? live.devices.filter((d) => d.client_id === id).length,
        tally: c?.tally ?? null,
        tiles,
        worst: c?.worst_health ?? Math.max(...tiles.map((t) => t.health))
      });
    }
    return out.sort((a, b) => b.worst - a.worst || a.name.localeCompare(b.name));
  });

  async function loadAlerts() {
    try {
      const r = await call(api.GET('/api/alerts', { params: { query: { state: ['open'], limit: 5 } } }));
      alerts = r.items;
      alertsTotal = r.total;
      alertsError = false;
    } catch {
      alertsError = true;
    }
  }
  const refreshAlerts = debounce(() => void loadAlerts(), 150);

  onMount(() => {
    void loadAlerts();
    void live.loadClients();
    if (live.status === 'idle' || live.status === 'error') void live.refresh();
    const t = setInterval(() => (now = Date.now()), 1000);
    const sk = setTimeout(() => (showSkeleton = true), 150);
    const off = live.on((e) => {
      if (e.type === 'alert.opened' || e.type === 'alert.updated' || e.type === 'poll') refreshAlerts();
    });
    return () => {
      clearInterval(t);
      clearTimeout(sk);
      off();
      clearTimeout(hoverTimer);
    };
  });

  function openDrawer(id: string, el: HTMLElement) {
    drawerReturn = el;
    hover = null;
    const d = live.byId(id);
    if (d) prefs.pushRecent({ id, hostname: d.hostname, client: live.clients.find((c) => c.id === d.client_id)?.name ?? '' });
    router.setQuery('device', id);
  }
  function closeDrawer() {
    router.setQuery('device', null);
  }
  function toggle(id: string) {
    const s = new Set(selected);
    if (s.has(id)) s.delete(id);
    else s.add(id);
    selected = s;
  }
  function showHover(id: string, el: HTMLElement, delay: number) {
    clearTimeout(hoverTimer);
    hoverTimer = setTimeout(() => (hover = { id, el }), delay);
  }
  function hideHover() {
    clearTimeout(hoverTimer);
    hover = null;
  }
  function clearFilters() {
    fClients = [];
    fOs = [];
    fStatus = [];
    fTags = [];
    fAlerts = false;
    qInput = '';
    q = '';
  }
  function toggleStatus(s: Status) {
    fStatus = fStatus.length === 1 && fStatus[0] === s ? [] : [s];
  }

  function onKey(e: KeyboardEvent) {
    if (pageKeysBlocked(e)) return;
    if (e.key === '/') {
      e.preventDefault();
      filterEl?.focus();
    } else if (e.key === 'c') {
      e.preventDefault();
      document.querySelector<HTMLButtonElement>('#f-client')?.click();
    } else if (e.key === 'R' && e.shiftKey) {
      e.preventDefault();
      if (selected.size) ui.openRun({ deviceIds: [...selected] });
    }
  }

  const densities: { v: Density; label: string }[] = [
    { v: 'compact', label: 'Compact' },
    { v: 'comfortable', label: 'Comfortable' },
    { v: 'large', label: 'Large' }
  ];
  const s = $derived(live.summary);
  const legendNote = $derived(
    `Colour = worst of CPU, memory, disk${live.updatedAt ? ` · Updated ${ago(new Date(live.updatedAt).toISOString(), now)}` : ''}`
  );
</script>

<svelte:window onkeydown={onKey} />

<TopBar title="Fleet">
  <Select id="f-client" variant="chip" multi label="Client" options={live.clients.map((c) => ({ value: c.id, label: c.name }))} bind:values={fClients} />
  <Select variant="chip" multi label="OS" options={[{ value: 'windows', label: 'Windows' }, { value: 'macos', label: 'macOS' }, { value: 'linux', label: 'Linux' }]} bind:values={fOs} />
  <Select variant="chip" multi label="Status" options={[{ value: 'online', label: 'Online' }, { value: 'degraded', label: 'Degraded' }, { value: 'offline', label: 'Offline' }]} bind:values={fStatus} />
  <Select variant="chip" multi label="Tag" allLabel="Any" options={live.tags.map((t) => ({ value: t, label: t }))} bind:values={fTags} />
  <div class="fsearch">
    <Icon name="search" size={13} />
    <input bind:this={filterEl} bind:value={qInput} oninput={() => setQ(qInput)} placeholder="Filter hostnames" aria-label="Filter hostnames" aria-keyshortcuts="/" spellcheck="false" />
  </div>
  <div class="seg" role="radiogroup" aria-label="Tile density">
    {#each densities as dn (dn.v)}
      <button type="button" role="radio" aria-checked={prefs.density === dn.v} onclick={() => prefs.setDensity(dn.v)}>{dn.label}</button>
    {/each}
  </div>
</TopBar>

<main class="page">
  {#if live.conn === 'polling' || live.conn === 'offline'}
    <div class="banner" class:off={live.conn === 'offline'} role="status">
      <Icon name="info" size={14} />
      {live.conn === 'polling' ? 'Live updates paused. Polling every 10 s.' : "Can't reach the API. Retrying every 10 s; the grid shows the last known state."}
    </div>
  {/if}

  <div class="summary">
    <div class="counters" role="group" aria-label="Fleet summary, filter by status">
      <button type="button" class="ctr" aria-pressed={fStatus.length === 1 && fStatus[0] === 'online'} onclick={() => toggleStatus('online')}>
        <b class="tabular">{s?.online ?? '–'}</b><span class="label">Online</span>
      </button>
      <button type="button" class="ctr warn" aria-pressed={fStatus.length === 1 && fStatus[0] === 'degraded'} onclick={() => toggleStatus('degraded')}>
        <b class="tabular">{s?.degraded ?? '–'}</b><span class="label">Degraded</span>
      </button>
      <button type="button" class="ctr offl" aria-pressed={fStatus.length === 1 && fStatus[0] === 'offline'} onclick={() => toggleStatus('offline')}>
        <b class="tabular">{s?.offline ?? '–'}</b><span class="label">Offline</span>
      </button>
      <button type="button" class="ctr" class:crit={(s?.open_alerts.critical ?? 0) > 0} aria-pressed={fAlerts} onclick={() => (fAlerts = !fAlerts)}>
        <b class="tabular">{s?.open_alerts.total ?? '–'}</b><span class="label">Open alerts{s?.open_alerts.critical ? ` · ${s.open_alerts.critical} critical` : ''}</span>
      </button>
    </div>
    {#if anyFilter}<Button size="sm" variant="ghost" icon="x" onclick={clearFilters}>Clear filters</Button>{/if}
    <div class="legend" aria-label="Legend">
      <span class="lg"><i class="sw h0"></i>Healthy</span>
      <span class="lg"><i class="sw h1"></i><i class="sw h2"></i><i class="sw h3"></i><i class="sw h4"></i>Critical</span>
      <span class="lg"><i class="sw off"></i>Offline</span>
      <span class="lg"><i class="sw h0 srvn"></i>Server</span>
      <span class="note">{legendNote}</span>
    </div>
  </div>

  {#if live.status === 'error' && !live.devices.length}
    <StatePanel kind="error" message="Couldn't load the fleet. The API didn't respond." onretry={() => live.refresh()} />
  {:else if live.status !== 'ready' && !live.devices.length}
    {#if showSkeleton}
      <div class="skgrid" aria-busy="true" aria-label="Loading fleet">
        {#each Array(6) as _, i (i)}
          <div>
            <div class="skel" style="height: 18px; width: 60%; margin-bottom: 14px"></div>
            <div class="ghost">{#each Array(38) as _, j (j)}<i class="skel"></i>{/each}</div>
          </div>
        {/each}
      </div>
    {/if}
  {:else if !live.devices.length}
    <StatePanel icon="grid" message="No devices have checked in yet. The built-in simulator starts devices within a few seconds. If it stays empty, check MUSTER_SIMULATOR=on." />
  {:else if !filtered.length}
    <StatePanel message="No devices match these filters.">
      <Button size="sm" onclick={clearFilters}>Clear filters</Button>
    </StatePanel>
  {:else}
    <FleetGrid
      {sections}
      total={filtered.length}
      {selected}
      hoverCardId={hover ? { device: hover.id, id: 'fleet-hover' } : null}
      onopen={openDrawer}
      ontoggle={toggle}
      onclearselection={() => (selected = new Set())}
      onhover={(id, el) => showHover(id, el, 120)}
      onunhover={hideHover}
      onkeyfocus={(id, el) => showHover(id, el, 300)}
    />
  {/if}

  {#if live.devices.length}
    <section class="panel alerts" aria-labelledby="oa-h">
      <div class="panel-head">
        <h2 id="oa-h" class="label">Open alerts</h2>
        <a class="link more" href="/alerts">View all {alertsTotal} · press <kbd>g</kbd> <kbd>a</kbd></a>
      </div>
      {#if alertsError}
        <StatePanel kind="error" compact message="Couldn't load alerts." onretry={loadAlerts} />
      {:else if alerts && !alerts.length}
        <p class="none">Inbox zero. No open alerts across {plural(live.clients.length, 'client')}.</p>
      {:else if alerts}
        <table class="mtable">
          <thead class="sr-only"><tr><th>Severity</th><th>Device</th><th>Client</th><th>Monitor</th><th>Value</th><th>Age</th><th>State</th></tr></thead>
          <tbody>
            {#each alerts as a (a.id)}
              <tr class="clickable" onclick={() => router.navigate(`/alerts?alert=${a.id}`)}>
                <td style="width: 1%"><Badge kind={a.severity} /></td>
                <td><a class="mono host" href="/alerts?alert={a.id}">{a.hostname}</a></td>
                <td class="dim">{a.client_name}</td>
                <td>{a.monitor_name}</td>
                <td class="mono dim">{pct(a.last_value, 1)}</td>
                <td class="num dim">{age(a.opened_at, now)}</td>
                <td style="width: 1%"><Badge kind={a.state} /></td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>
  {/if}
</main>

{#if selected.size}
  <div class="selbar" role="region" aria-label="Selection">
    <span><b>{selected.size}</b> selected</span>
    <Button size="sm" variant="primary" icon="play" kbd="⇧R" onclick={() => ui.openRun({ deviceIds: [...selected] })}>Run script</Button>
    <Button size="sm" variant="ghost" onclick={() => (selected = new Set())}>Clear</Button>
  </div>
{/if}

{#if hover && !drawerId}
  <HoverCard deviceId={hover.id} anchor={hover.el} id="fleet-hover" />
{/if}

{#if drawerId}
  {#key drawerId}
    <DeviceDrawer deviceId={drawerId} onclose={closeDrawer} returnFocus={drawerReturn} />
  {/key}
{/if}

<style>
  .page { flex: 1; overflow-y: auto; padding: 18px 20px 28px; display: flex; flex-direction: column; gap: 18px; min-height: 0; }
  .banner { display: flex; align-items: center; gap: 8px; padding: 8px 12px; border-radius: var(--radius-sm); background: var(--warn-soft); color: var(--warn-fg); font-weight: 500; }
  .banner.off { background: var(--crit-soft); color: var(--crit-fg); }
  .summary { display: flex; align-items: flex-end; gap: 24px; flex-wrap: wrap; }
  .counters { display: flex; gap: 8px; }
  .ctr { all: unset; cursor: pointer; display: flex; flex-direction: column; gap: 2px; padding: 4px 10px 4px 0; margin-right: 18px; border-radius: var(--radius-sm); }
  .ctr b { font-size: var(--text-2xl); line-height: 1.1; font-weight: 500; color: var(--fg); }
  .ctr .label { color: var(--fg-muted); font-size: 11.5px; }
  .ctr.warn b { color: var(--warn-fg); }
  .ctr.offl b { color: var(--fg-muted); }
  .ctr.crit b { color: var(--crit-fg); }
  .ctr[aria-pressed='true'] { box-shadow: inset 0 -2px 0 var(--accent); }
  .ctr:hover .label { color: var(--fg); }
  .ctr:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
  .legend { margin-left: auto; display: flex; align-items: center; gap: 14px; color: var(--fg-muted); font-size: var(--text-xs); flex-wrap: wrap; padding-bottom: 8px; }
  .lg { display: inline-flex; align-items: center; gap: 4px; }
  .sw { width: 11px; height: 11px; border-radius: 2px; display: inline-block; }
  .h0 { background: var(--health-0); } .h1 { background: var(--health-1); } .h2 { background: var(--health-2); } .h3 { background: var(--health-3); } .h4 { background: var(--health-4); }
  .sw.off { background-color: var(--health-off); background-image: repeating-linear-gradient(45deg, color-mix(in srgb, var(--fg-subtle) 60%, transparent) 0 1px, transparent 1px 3px); }
  .srvn { clip-path: polygon(4px 0, 100% 0, 100% 100%, 0 100%, 0 4px); }
  .note { color: var(--fg-subtle-text); }
  .fsearch { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 8px; border: 1px solid var(--line-strong); border-radius: var(--radius-sm); background: var(--surface); color: var(--fg-subtle-text); width: 160px; }
  .fsearch input { border: 0; background: transparent; color: var(--fg); font-size: 12.5px; width: 100%; min-width: 0; }
  .fsearch input:focus { outline: none; }
  .fsearch:focus-within { outline: 2px solid var(--focus-ring); }
  .seg { display: inline-flex; border: 1px solid var(--line-strong); border-radius: var(--radius-sm); overflow: hidden; height: 28px; }
  .seg button { all: unset; cursor: pointer; padding: 0 10px; font-size: 12.5px; color: var(--fg-muted); line-height: 26px; }
  .seg button + button { border-left: 1px solid var(--line); }
  .seg button[aria-checked='true'] { background: var(--surface-2); color: var(--fg); font-weight: 500; }
  .seg button:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .skgrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(360px, 1fr)); gap: 28px; }
  .ghost { display: flex; flex-wrap: wrap; gap: 4px; }
  .ghost i { width: 22px; height: 22px; border-radius: 3px; display: block; }
  .alerts { overflow: hidden; }
  .alerts .panel-head { height: 36px; }
  .more { margin-left: auto; font-size: var(--text-xs); display: inline-flex; align-items: center; gap: 4px; }
  .none { padding: 14px; margin: 0; color: var(--fg-muted); }
  .host { color: var(--fg); text-decoration: none; font-size: 12.5px; }
  .host:hover { text-decoration: underline; }
  .dim { color: var(--fg-muted); }
  .selbar { position: fixed; left: 50%; bottom: 20px; transform: translateX(-50%); display: flex; align-items: center; gap: 10px; background: var(--surface); border: 1px solid var(--line-strong); box-shadow: var(--shadow-3); border-radius: var(--radius-md); padding: 6px 8px 6px 14px; z-index: var(--z-sticky); animation: pop-in var(--duration-base) var(--ease-out); }
  @media (max-width: 1400px) { .seg button { padding: 0 7px; } .fsearch { width: 130px; } }
</style>
