<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { ApiError, api, call, type Schemas } from '../lib/api/client';
  import Badge from '../lib/components/Badge.svelte';
  import Button from '../lib/components/Button.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import LineChart from '../lib/components/LineChart.svelte';
  import Select from '../lib/components/Select.svelte';
  import StatePanel from '../lib/components/StatePanel.svelte';
  import TopBar from '../lib/components/TopBar.svelte';
  import { age, dateTime, debounce, metricLabel, pct, plural } from '../lib/format';
  import { pageKeysBlocked } from '../lib/keys';
  import { router } from '../lib/router.svelte';
  import { live } from '../lib/stores/live.svelte';
  import { toasts } from '../lib/stores/toasts.svelte';

  type Sev = Schemas['Severity'];
  type St = Schemas['AlertState'];
  type Alert = Schemas['AlertSummary'];

  let fSev = $state<Sev[]>([]);
  let fState = $state<St[]>(['open']);
  let fClient = $state<string | null>(null);
  let qInput = $state('');
  let q = $state('');
  let items = $state<Alert[]>([]);
  let total = $state(0);
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let showSkel = $state(false);
  let activeId = $state<string | null>(router.query.get('alert'));
  let checked = $state(new Set<string>());
  let detail = $state<Schemas['AlertDetail'] | null>(null);
  let detailError = $state(false);
  let busy = $state<string | null>(null);
  let arrivals = $state('');
  let now = $state(Date.now());
  let listEl: HTMLDivElement | null = $state(null);
  let paneEl: HTMLElement | null = $state(null);
  let searchEl: HTMLInputElement | null = $state(null);
  let reqId = 0;

  const active = $derived(items.find((a) => a.id === activeId) ?? null);
  const isDefaultFilter = $derived(!fSev.length && fState.length === 1 && fState[0] === 'open' && !fClient && !q);

  async function load() {
    const my = ++reqId;
    try {
      const r = await call(
        api.GET('/api/alerts', {
          params: { query: { state: fState.length ? fState : undefined, severity: fSev.length ? fSev : undefined, client_id: fClient ?? undefined, q: q || undefined, limit: 200 } }
        })
      );
      if (my !== reqId) return;
      items = r.items;
      total = r.total;
      status = 'ready';
      if (!activeId || !items.some((a) => a.id === activeId)) activeId = items[0]?.id ?? null;
      checked = new Set([...checked].filter((id) => items.some((a) => a.id === id)));
    } catch {
      if (my === reqId && status !== 'ready') status = 'error';
    }
  }
  const reload = debounce(() => void load(), 150);
  const searchNow = debounce(() => {
    q = qInput.trim();
    void load();
  }, 150);

  async function loadDetail(id: string) {
    detailError = false;
    try {
      const d = await call(api.GET('/api/alerts/{alert_id}', { params: { path: { alert_id: id } } }));
      if (id === activeId) detail = d;
    } catch {
      if (id === activeId) detailError = true;
    }
  }
  const reloadDetail = debounce((id: string) => void loadDetail(id), 150);

  $effect(() => {
    const id = activeId;
    if (!id) {
      detail = null;
      return;
    }
    if (detail?.id !== id) detail = null;
    reloadDetail(id);
    router.setQuery('alert', id);
  });

  onMount(() => {
    void load();
    void live.loadClients();
    const sk = setTimeout(() => (showSkel = true), 150);
    const t = setInterval(() => (now = Date.now()), 5000);
    let fresh = 0;
    const announce = debounce(() => {
      arrivals = `${plural(fresh, 'new alert')}`;
      fresh = 0;
    }, 600);
    const off = live.on((e) => {
      if (e.type === 'alert.opened') {
        fresh++;
        announce();
        reload();
      } else if (e.type === 'alert.updated') {
        const i = items.findIndex((a) => a.id === e.alert.id);
        if (i >= 0) applyUpdate(e.alert, false);
        else reload();
        if (e.alert.id === activeId) reloadDetail(e.alert.id);
      } else if (e.type === 'poll') reload();
    });
    return () => {
      clearTimeout(sk);
      clearInterval(t);
      off();
    };
  });

  /** replace an alert; drop it (and advance) when the state filter excludes its new state */
  function applyUpdate(a: Alert, advance = true) {
    const i = items.findIndex((x) => x.id === a.id);
    if (i < 0) return;
    if (fState.length && !fState.includes(a.state)) {
      const next = items[i + 1] ?? items[i - 1] ?? null;
      items = items.filter((x) => x.id !== a.id);
      total = Math.max(0, total - 1);
      checked.delete(a.id);
      checked = new Set(checked);
      if (activeId === a.id && advance) activeId = next?.id ?? null;
      else if (activeId === a.id) activeId = next?.id ?? null;
    } else {
      items[i] = a;
      if (a.id === activeId) reloadDetail(a.id);
    }
  }

  async function act(kind: 'ack' | 'resolve', a: Alert, quiet = false) {
    busy = `${kind}-${a.id}`;
    try {
      const r =
        kind === 'ack'
          ? await call(api.POST('/api/alerts/{alert_id}/ack', { params: { path: { alert_id: a.id } } }))
          : await call(api.POST('/api/alerts/{alert_id}/resolve', { params: { path: { alert_id: a.id } } }));
      applyUpdate(r);
      if (!quiet)
        toasts.show(`${kind === 'ack' ? 'Acknowledged' : 'Resolved'} ${a.hostname} · ${a.monitor_name}`, {
          action: { label: 'Undo', run: () => void undo(a) }
        });
      return true;
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        toasts.show(`${a.hostname} · ${a.monitor_name} changed state before this action. The list is refreshed.`, { kind: 'warn' });
        void load();
      } else toasts.error(`Couldn't ${kind === 'ack' ? 'acknowledge' : 'resolve'} ${a.hostname}. The API didn't respond. Try again.`);
      return false;
    } finally {
      busy = null;
    }
  }

  async function undo(a: Alert) {
    try {
      await call(api.POST('/api/alerts/{alert_id}/reopen', { params: { path: { alert_id: a.id } } }));
      toasts.show(`Reopened ${a.hostname} · ${a.monitor_name}`, { kind: 'info' });
      await load();
    } catch {
      toasts.error(`Couldn't undo. The alert was auto-resolved or a newer alert is open.`);
    }
  }

  async function ackSelected() {
    const targets = items.filter((a) => checked.has(a.id) && a.state === 'open');
    if (!targets.length) return;
    let ok = 0;
    for (const a of targets) if (await act('ack', a, true)) ok++;
    checked = new Set();
    toasts.show(`Acknowledged ${plural(ok, 'alert')}`);
  }

  async function move(delta: number) {
    if (!items.length) return;
    const i = items.findIndex((a) => a.id === activeId);
    const n = Math.min(items.length - 1, Math.max(0, (i < 0 ? 0 : i) + delta));
    activeId = items[n].id;
    await tick();
    listEl?.querySelector(`#al-${activeId}`)?.scrollIntoView({ block: 'nearest' });
  }

  function toggleCheck(id: string) {
    const s = new Set(checked);
    if (s.has(id)) s.delete(id);
    else s.add(id);
    checked = s;
  }
  function toggleSev(s: Sev) {
    fSev = fSev.includes(s) ? fSev.filter((x) => x !== s) : [...fSev, s];
    reload();
  }

  function onKey(e: KeyboardEvent) {
    if (pageKeysBlocked(e)) return;
    const tgt = e.target as HTMLElement;
    const onControl = tgt.closest('button, a, [role=tab]') !== null;
    switch (e.key) {
      case 'j':
      case 'ArrowDown':
        if (e.key === 'ArrowDown' && tgt !== listEl) return;
        void move(1);
        break;
      case 'k':
      case 'ArrowUp':
        if (e.key === 'ArrowUp' && tgt !== listEl) return;
        void move(-1);
        break;
      case 'a':
        if (active && active.state === 'open') void act('ack', active);
        break;
      case 'A':
        void ackSelected();
        break;
      case 'r':
        if (active && active.state !== 'resolved') void act('resolve', active);
        break;
      case 'Enter':
        if (onControl || !active) return;
        router.navigate(`/devices/${active.device_id}`);
        break;
      case 'o':
        paneEl?.focus();
        break;
      case 'x':
        if (active) toggleCheck(active.id);
        break;
      case '1':
        toggleSev('critical');
        break;
      case '2':
        toggleSev('warning');
        break;
      case '3':
        toggleSev('info');
        break;
      case '/':
        searchEl?.focus();
        break;
      default:
        return;
    }
    e.preventDefault();
  }

  const stateOpts: { value: St; label: string }[] = [
    { value: 'open', label: 'Open' },
    { value: 'acknowledged', label: 'Acknowledged' },
    { value: 'resolved', label: 'Resolved' }
  ];
  const sevOpts: { value: Sev; label: string; hint: string }[] = [
    { value: 'critical', label: 'Critical', hint: '1' },
    { value: 'warning', label: 'Warning', hint: '2' },
    { value: 'info', label: 'Info', hint: '3' }
  ];
  const timelineWord = { opened: 'Opened', acknowledged: 'Acknowledged', reopened: 'Reopened', resolved: 'Resolved' } as const;
</script>

<svelte:window onkeydown={onKey} />

<TopBar title="Alerts">
  <Select variant="chip" multi label="Severity" options={sevOpts} bind:values={fSev} onchangemulti={() => reload()} />
  <Select variant="chip" multi label="State" allLabel="Any" options={stateOpts} bind:values={fState} onchangemulti={() => reload()} />
  <Select variant="chip" label="Client" options={live.clients.map((c) => ({ value: c.id, label: c.name }))} bind:value={fClient} onchange={() => reload()} />
  <div class="fsearch">
    <Icon name="search" size={13} />
    <input
      bind:this={searchEl}
      bind:value={qInput}
      oninput={() => searchNow()}
      placeholder="Search host or monitor"
      aria-label="Search alerts"
      aria-keyshortcuts="/"
    />
  </div>
</TopBar>

<main class="split">
  <section class="left" aria-labelledby="al-list-h">
    <div class="lh">
      <h2 id="al-list-h" class="label">{status === 'ready' ? `${plural(total, 'alert')}` : 'Alerts'}</h2>
      {#if checked.size}
        <span class="selinfo">{checked.size} selected</span>
        <Button size="sm" kbd="⇧A" onclick={ackSelected}>Acknowledge selected</Button>
      {/if}
      <span class="hints" aria-hidden="true"><kbd>j</kbd><kbd>k</kbd> move <kbd>a</kbd> ack <kbd>r</kbd> resolve <kbd>↵</kbd> open</span>
      <span class="sr-only" role="status" aria-live="polite">{arrivals}</span>
    </div>
    {#if status === 'error'}
      <StatePanel kind="error" message="Couldn't load alerts." onretry={load} />
    {:else if status === 'loading'}
      {#if showSkel}
        <div class="skrows" aria-busy="true" aria-label="Loading alerts">{#each Array(8) as _, i (i)}<div class="skel"></div>{/each}</div>
      {/if}
    {:else if !items.length}
      {#if isDefaultFilter}
        <StatePanel icon="check" message="Inbox zero. No open alerts across {plural(live.clients.length || 6, 'client')}.">
          <span class="chip">State: Open</span>
        </StatePanel>
      {:else}
        <StatePanel message="No alerts match these filters.">
          <Button size="sm" onclick={() => { fSev = []; fState = ['open']; fClient = null; qInput = ''; q = ''; void load(); }}>Clear filters</Button>
        </StatePanel>
      {/if}
    {:else}
      <div
        bind:this={listEl}
        class="list"
        role="listbox"
        tabindex="0"
        aria-label="Alerts, sorted by severity then age"
        aria-activedescendant={activeId ? `al-${activeId}` : undefined}
      >
        {#each items as a (a.id)}
          <div
            id="al-{a.id}"
            role="option"
            tabindex="-1"
            aria-selected={a.id === activeId}
            aria-checked={checked.has(a.id)}
            class="row sev-{a.severity}"
            class:act={a.id === activeId}
            onclick={(e) => (e.shiftKey ? toggleCheck(a.id) : (activeId = a.id))}
            ondblclick={() => router.navigate(`/devices/${a.device_id}`)}
            onkeydown={() => {}}
          >
            <span class="stripe" aria-hidden="true"></span>
            <span class="cb" class:on={checked.has(a.id)} aria-hidden="true">{#if checked.has(a.id)}<Icon name="check" size={11} stroke={2.5} />{/if}</span>
            <Badge kind={a.severity} />
            <span class="mono host" title={a.hostname}>{a.hostname}</span>
            <span class="mon">{a.monitor_name} <span class="dim">· {pct(a.last_value, 1)}</span></span>
            <span class="client dim">{a.client_name}</span>
            <span class="age dim tabular">{age(a.opened_at, now)}</span>
            <span class="st"><Badge kind={a.state} /></span>
          </div>
        {/each}
      </div>
    {/if}
  </section>

  <section class="right" bind:this={paneEl} tabindex="-1" aria-labelledby="why-h" aria-live="polite">
    {#if !active}
      <h2 id="why-h" class="sr-only">Why this alert</h2>
      {#if status === 'ready'}<p class="pane-empty">Select an alert to see why it opened.</p>{/if}
    {:else}
      <header class="ph">
        <p class="label">Why this alert</p>
        <h2 id="why-h"><span class="mono">{active.hostname}</span> · {active.monitor_name}</h2>
        <div class="badges"><Badge kind={active.severity} /><Badge kind={active.state} /><span class="dim">{active.client_name} · opened {dateTime(active.opened_at)}</span></div>
      </header>
      {#if detailError}
        <StatePanel kind="error" compact message="Couldn't load the explanation." onretry={() => active && loadDetail(active.id)} />
      {:else if !detail}
        <div class="skel" style="height: 24px; width: 70%"></div>
        <div class="skel" style="height: 160px; margin-top: 12px"></div>
      {:else}
        <div class="block">
          <h3 class="label">Rule</h3>
          <p class="rule">{detail.rule.text}</p>
        </div>
        <div class="block">
          <h3 class="label">Evidence · samples that tripped it</h3>
          <LineChart
            points={detail.evidence.map((p) => ({ ts: p.ts, value: p.value, breached: p.breached }))}
            color={detail.metric === 'disk_free' ? 'disk' : detail.metric}
            threshold={detail.rule.threshold}
            showDots
            height={160}
            title={metricLabel[detail.metric]}
            label="{metricLabel[detail.metric]} evidence, {detail.evidence.filter((p) => p.breached).length} of {detail.evidence.length} samples breached the {detail.rule.threshold} percent threshold"
          />
        </div>
        <div class="block">
          <h3 class="label">Hysteresis</h3>
          <p>{detail.hysteresis.text}</p>
          <div class="hyst" aria-hidden="true">
            <span class="hl">Breaches to open</span>
            <span class="pips">{#each Array(detail.hysteresis.breach_count) as _, i (i)}<i class="pip b"></i>{/each}</span>
            <span class="hl">Healthy to resolve</span>
            <span class="pips">{#each Array(detail.hysteresis.clear_count) as _, i (i)}<i class="pip" class:h={i < detail.hysteresis.consecutive_healthy}></i>{/each}<span class="dim">{detail.hysteresis.consecutive_healthy} of {detail.hysteresis.clear_count}</span></span>
          </div>
        </div>
        <div class="block">
          <h3 class="label">Timeline</h3>
          <ol class="tl">
            {#each detail.timeline as ev, i (i)}
              <li><span class="tdot k-{ev.kind}"></span><b>{timelineWord[ev.kind]}</b> <span class="dim">by {ev.actor} · {dateTime(ev.at)}</span></li>
            {/each}
          </ol>
        </div>
      {/if}
      <div class="actions">
        <Button variant="primary" kbd="a" disabled={active.state !== 'open'} loading={busy === `ack-${active.id}`} onclick={() => active && act('ack', active)}>Acknowledge</Button>
        <Button kbd="r" disabled={active.state === 'resolved'} loading={busy === `resolve-${active.id}`} onclick={() => active && act('resolve', active)}>Resolve</Button>
        <Button variant="ghost" icon="external" kbd="↵" onclick={() => active && router.navigate(`/devices/${active.device_id}`)}>Open device</Button>
      </div>
    {/if}
  </section>
</main>

<style>
  .split { flex: 1; min-height: 0; display: grid; grid-template-columns: 55fr 45fr; }
  .left { display: flex; flex-direction: column; min-height: 0; border-right: 1px solid var(--line); }
  .lh { display: flex; align-items: center; gap: 10px; height: 40px; padding: 0 16px; border-bottom: 1px solid var(--line); flex-shrink: 0; }
  .lh h2 { margin: 0; }
  .selinfo { color: var(--accent); font-weight: 500; }
  .hints { margin-left: auto; color: var(--fg-subtle-text); font-size: var(--text-xs); display: inline-flex; gap: 4px; align-items: center; white-space: nowrap; }
  .list { flex: 1; overflow-y: auto; min-height: 0; }
  .list:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .row { position: relative; display: grid; grid-template-columns: 14px 84px minmax(110px, 1.1fr) minmax(120px, 1.3fr) minmax(80px, 0.9fr) 52px 112px; align-items: center; gap: 10px; height: 34px; padding: 0 12px 0 16px; border-bottom: 1px solid var(--line); cursor: pointer; }
  .row:hover { background: var(--surface-2); }
  .row.act { background: var(--accent-soft); box-shadow: inset 2px 0 0 var(--accent); }
  .stripe { position: absolute; left: 0; top: 0; bottom: 0; width: 3px; }
  .row.act .stripe { display: none; }
  .sev-critical .stripe { background: var(--crit); }
  .sev-warning .stripe { background: var(--warn); }
  .sev-info .stripe { background: var(--info); }
  .cb { width: 12px; height: 12px; border: 1px solid var(--line-strong); border-radius: 3px; display: grid; place-items: center; color: var(--fg-on-accent); }
  .cb.on { background: var(--accent); border-color: var(--accent); }
  .host { font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mon, .client { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .age { text-align: right; }
  .dim { color: var(--fg-muted); }
  .skrows { padding: 8px 16px; display: flex; flex-direction: column; gap: 6px; }
  .skrows .skel { height: 26px; }
  .chip { font-size: var(--text-xs); padding: 2px 8px; border: 1px solid var(--line-strong); border-radius: var(--radius-pill); }
  .right { overflow-y: auto; min-height: 0; padding: 18px 22px; display: flex; flex-direction: column; gap: 16px; background: var(--surface); }
  .right:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  .pane-empty { color: var(--fg-muted); margin: 40px auto; }
  .ph h2 { font-size: var(--text-lg); font-weight: 600; margin: 4px 0 8px; }
  .ph .label { margin: 0; }
  .badges { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; font-size: var(--text-xs); }
  .block h3 { margin: 0 0 6px; }
  .block p { margin: 0; }
  .rule { font-size: var(--text-base); }
  .hyst { display: grid; grid-template-columns: auto 1fr; gap: 6px 12px; margin-top: 10px; align-items: center; font-size: var(--text-xs); }
  .hl { color: var(--fg-subtle-text); }
  .pips { display: flex; gap: 3px; align-items: center; }
  .pips .dim { margin-left: 6px; }
  .pip { width: 14px; height: 8px; border-radius: 2px; background: var(--surface-3); display: inline-block; }
  .pip.b { background: var(--crit); }
  .pip.h { background: var(--ok); }
  .tl { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .tl li { display: flex; align-items: center; gap: 8px; }
  .tdot { width: 8px; height: 8px; border-radius: 50%; background: var(--fg-subtle); }
  .k-opened { background: var(--crit); }
  .k-acknowledged { background: var(--warn); }
  .k-resolved { background: var(--ok); }
  .actions { display: flex; gap: 8px; margin-top: auto; padding-top: 12px; border-top: 1px solid var(--line); }
  .fsearch { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 8px; border: 1px solid var(--line-strong); border-radius: var(--radius-sm); background: var(--surface); color: var(--fg-subtle-text); width: 200px; }
  .fsearch input { border: 0; background: transparent; color: var(--fg); font-size: 12.5px; width: 100%; }
  .fsearch input:focus { outline: none; }
  .fsearch:focus-within { outline: 2px solid var(--focus-ring); }
  @media (max-width: 1100px) { .split { grid-template-columns: 1fr; grid-template-rows: minmax(180px, 38%) 1fr; } .right { border-top: 1px solid var(--line); } .row { grid-template-columns: 14px 84px 1fr 1fr 52px 112px; } .client { display: none; } }
</style>
