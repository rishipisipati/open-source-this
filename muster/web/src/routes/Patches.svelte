<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { ApiError, api, call, type Schemas } from '../lib/api/client';
  import Badge from '../lib/components/Badge.svelte';
  import Button from '../lib/components/Button.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Input from '../lib/components/Input.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import RingLanes from '../lib/components/RingLanes.svelte';
  import StatePanel from '../lib/components/StatePanel.svelte';
  import Tabs from '../lib/components/Tabs.svelte';
  import TopBar from '../lib/components/TopBar.svelte';
  import { age, date, dateTime, debounce, duration, osLabel, plural, ringLabel } from '../lib/format';
  import { pageKeysBlocked } from '../lib/keys';
  import { router } from '../lib/router.svelte';
  import { live } from '../lib/stores/live.svelte';
  import { toasts } from '../lib/stores/toasts.svelte';

  type Tab = 'catalogue' | 'rollouts';
  let { tab, rolloutId }: { tab: Tab; rolloutId: string | null } = $props();

  let patches = $state<Schemas['Patch'][]>([]);
  let pStatus = $state<'loading' | 'ready' | 'error'>('loading');
  let rollouts = $state<Schemas['Rollout'][]>([]);
  let rStatus = $state<'loading' | 'ready' | 'error'>('loading');
  let detail = $state<Schemas['RolloutDetail'] | null>(null);
  let dError = $state(false);
  let showSkel = $state(false);
  let approving = $state<Schemas['Patch'] | null>(null);
  let approveBusy = $state(false);
  let approveError = $state<string | null>(null);
  let confirm = $state<'resume' | 'cancel' | null>(null);
  let acting = $state<string | null>(null);
  let thresholds = $state<Record<string, number>>({});
  let thrError = $state<string | null>(null);
  let thrBusy = $state(false);
  let now = $state(Date.now());
  let listEl: HTMLElement | null = $state(null);

  async function loadPatches() {
    try {
      patches = (await call(api.GET('/api/patches'))).items;
      pStatus = 'ready';
    } catch {
      if (pStatus !== 'ready') pStatus = 'error';
    }
  }
  async function loadRollouts() {
    try {
      rollouts = (await call(api.GET('/api/rollouts', { params: { query: { limit: 100 } } }))).items;
      rStatus = 'ready';
      if (tab === 'rollouts' && !rolloutId && rollouts[0]) router.navigate(`/patches/rollouts/${rollouts[0].id}`, { replace: true });
    } catch {
      if (rStatus !== 'ready') rStatus = 'error';
    }
  }
  async function loadDetail(id: string) {
    dError = false;
    try {
      const d = await call(api.GET('/api/rollouts/{rollout_id}', { params: { path: { rollout_id: id } } }));
      if (id !== rolloutId) return;
      setDetail(d);
    } catch {
      if (id === rolloutId) dError = true;
    }
  }
  function setDetail(d: Schemas['RolloutDetail']) {
    detail = d;
    thresholds = Object.fromEntries(d.rings.map((r) => [r.ring, r.failure_threshold_pct]));
    const i = rollouts.findIndex((r) => r.id === d.id);
    if (i >= 0) rollouts[i] = d;
  }
  const refreshDetail = debounce((id: string) => void loadDetail(id), 150);
  const refreshAll = debounce(() => {
    void loadPatches();
    void loadRollouts();
  }, 150);

  $effect(() => {
    const id = rolloutId;
    detail = null;
    if (id) void loadDetail(id);
  });
  $effect(() => {
    if (tab === 'rollouts' && !rolloutId && rStatus === 'ready' && rollouts[0]) router.navigate(`/patches/rollouts/${rollouts[0].id}`, { replace: true });
  });

  onMount(() => {
    void loadPatches();
    void loadRollouts();
    const sk = setTimeout(() => (showSkel = true), 150);
    const t = setInterval(() => (now = Date.now()), 5000);
    const off = live.on((e) => {
      if (e.type === 'rollout.progress') {
        const i = rollouts.findIndex((r) => r.id === e.rollout.id);
        if (i >= 0) rollouts[i] = e.rollout;
        else refreshAll();
        if (detail && e.rollout.id === detail.id) {
          detail = { ...detail, ...e.rollout };
          refreshDetail(detail.id); // failed device list
        }
        void loadPatches();
      } else if (e.type === 'poll') {
        refreshAll();
        if (rolloutId) refreshDetail(rolloutId);
      }
    });
    return () => {
      clearTimeout(sk);
      clearInterval(t);
      off();
    };
  });

  async function approve() {
    if (!approving || approveBusy) return;
    approveBusy = true;
    approveError = null;
    try {
      const r = await call(api.POST('/api/rollouts', { body: { patch_id: approving.id } }));
      approving = null;
      rollouts = [r, ...rollouts.filter((x) => x.id !== r.id)];
      void loadPatches();
      toasts.show(`Approved ${r.patch_kb}. Review the rings, then start the rollout.`);
      router.navigate(`/patches/rollouts/${r.id}`);
    } catch (e) {
      approveError =
        e instanceof ApiError && e.status === 409
          ? 'This patch already has an active rollout. Open it from the Rollouts tab.'
          : "Couldn't approve the patch. The API didn't respond. Try again.";
    } finally {
      approveBusy = false;
    }
  }

  type Act = 'start' | 'pause' | 'resume' | 'cancel';
  async function act(kind: Act) {
    if (!detail || acting) return;
    acting = kind;
    const id = detail.id;
    const path = { params: { path: { rollout_id: id } } };
    try {
      const r =
        kind === 'start'
          ? await call(api.POST('/api/rollouts/{rollout_id}/start', path))
          : kind === 'pause'
            ? await call(api.POST('/api/rollouts/{rollout_id}/pause', path))
            : kind === 'resume'
              ? await call(api.POST('/api/rollouts/{rollout_id}/resume', path))
              : await call(api.POST('/api/rollouts/{rollout_id}/cancel', path));
      setDetail(r);
      const canary = r.rings.find((x) => x.ring === 'canary');
      const msg = {
        start: `Rollout started. Canary deploys to ${plural(canary?.device_count ?? 0, 'device')}.`,
        pause: 'Rollout paused. In-flight installs will finish.',
        resume: 'Rollout resumed.',
        cancel: 'Rollout cancelled.'
      }[kind];
      toasts.show(msg);
      void loadPatches();
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        toasts.show('The rollout changed state before this action. It is refreshed.', { kind: 'warn' });
        void loadDetail(id);
      } else toasts.error(`Couldn't ${kind} the rollout. The API didn't respond. Try again.`);
    } finally {
      acting = null;
      confirm = null;
    }
  }

  async function saveThresholds() {
    if (!detail) return;
    thrError = null;
    const rings = detail.rings.map((r) => ({ ring: r.ring, failure_threshold_pct: Number(thresholds[r.ring]) }));
    if (rings.some((r) => !(r.failure_threshold_pct >= 0 && r.failure_threshold_pct <= 100))) {
      thrError = 'Use a percent between 0 and 100 for each ring.';
      return;
    }
    thrBusy = true;
    try {
      setDetail(await call(api.PATCH('/api/rollouts/{rollout_id}', { params: { path: { rollout_id: detail.id } }, body: { rings } })));
      toasts.show('Failure thresholds saved');
    } catch (e) {
      thrError = e instanceof ApiError && e.problem?.errors?.length ? e.problem.errors[0].message : "Couldn't save thresholds. Try again.";
    } finally {
      thrBusy = false;
    }
  }

  async function moveList(delta: number) {
    if (!rollouts.length) return;
    const i = rollouts.findIndex((r) => r.id === rolloutId);
    const n = Math.min(rollouts.length - 1, Math.max(0, i + delta));
    router.navigate(`/patches/rollouts/${rollouts[n].id}`, { replace: true });
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-id="${rollouts[n].id}"]`)?.focus();
  }

  function onKey(e: KeyboardEvent) {
    if (pageKeysBlocked(e) || tab !== 'rollouts') return;
    if (e.key === 'j') void moveList(1);
    else if (e.key === 'k') void moveList(-1);
    else if (e.key === 's' && detail?.state === 'draft') void act('start');
    else if (e.key === 'p' && detail?.state === 'running') void act('pause');
    else if (e.key === 'p' && detail?.state === 'paused') void act('resume');
    else if (e.key === 'p' && detail?.state === 'halted') confirm = 'resume';
    else return;
    e.preventDefault();
  }

  const tabs: { value: Tab; label: string }[] = [
    { value: 'catalogue', label: 'Catalogue' },
    { value: 'rollouts', label: 'Rollouts' }
  ];
  const waiting = $derived(patches.filter((p) => p.status !== 'deployed'));
  const editable = $derived(!!detail && ['draft', 'paused', 'halted'].includes(detail.state));
  const haltedRing = $derived(detail?.rings.find((r) => r.state === 'halted') ?? null);
  const thrDirty = $derived(!!detail && detail.rings.some((r) => Number(thresholds[r.ring]) !== r.failure_threshold_pct));
</script>

<svelte:window onkeydown={onKey} />

<TopBar title="Patches" />
<main class="page">
  <div class="inner">
    <Tabs label="Patch sections" {tabs} value={tab} onchange={(v) => router.navigate(`/patches/${v}`)} />
    <div id="panel-{tab}" role="tabpanel" aria-labelledby="tab-{tab}" class="body">
      {#if tab === 'catalogue'}
        {#if pStatus === 'error'}
          <StatePanel kind="error" message="Couldn't load patches." onretry={loadPatches} />
        {:else if pStatus === 'loading'}
          {#if showSkel}<div class="skel" style="height: 280px" aria-busy="true" aria-label="Loading patches"></div>{/if}
        {:else if !waiting.length}
          <StatePanel icon="check" message="No patches are waiting. Everything on the fleet is current." />
        {:else}
          <section class="panel">
            <table class="mtable">
              <thead><tr><th>ID</th><th>Title</th><th>Severity</th><th>OS</th><th class="num">Released</th><th class="num">Devices needing it</th><th>Status</th><th><span class="sr-only">Actions</span></th></tr></thead>
              <tbody>
                {#each patches as p (p.id)}
                  <tr>
                    <td class="mono">{p.kb}</td>
                    <td class="trunc wide" title={p.title}>{p.title}</td>
                    <td><Badge kind={p.severity} /></td>
                    <td>{osLabel[p.os]}</td>
                    <td class="num">{date(p.released_at)}</td>
                    <td class="num">{p.devices_needing}</td>
                    <td><Badge kind={p.status} /></td>
                    <td class="num">
                      {#if p.status === 'available'}
                        <Button size="sm" variant="primary" onclick={() => { approving = p; approveError = null; }}>Approve</Button>
                      {:else if p.latest_rollout_id}
                        <a class="link" href="/patches/rollouts/{p.latest_rollout_id}">View rollout</a>
                      {/if}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </section>
        {/if}
      {:else if rStatus === 'error'}
        <StatePanel kind="error" message="Couldn't load rollouts." onretry={loadRollouts} />
      {:else if rStatus === 'loading'}
        {#if showSkel}
          <div class="lanes-skel" aria-busy="true" aria-label="Loading rollouts">{#each [0, 1, 2] as i (i)}<div class="skel"></div>{/each}</div>
        {/if}
      {:else if !rollouts.length}
        <StatePanel icon="download" message="No rollouts yet. Approve a patch to start one.">
          <a class="link" href="/patches/catalogue">Open the catalogue</a>
        </StatePanel>
      {:else}
        <div class="cols">
          <nav class="panel rlist" aria-label="Rollouts" bind:this={listEl}>
            <div class="panel-head"><h2>Rollouts</h2><span class="hint"><kbd>j</kbd><kbd>k</kbd></span></div>
            <ul>
              {#each rollouts as r (r.id)}
                <li>
                  <a href="/patches/rollouts/{r.id}" data-id={r.id} class:sel={r.id === rolloutId} aria-current={r.id === rolloutId ? 'page' : undefined}>
                    <span class="rt"><span class="mono">{r.patch_kb}</span><Badge kind={r.state} /></span>
                    <span class="rs">{r.patch_title}</span>
                    <span class="rm">{r.started_at ? `started ${age(r.started_at, now)} ago` : `drafted ${age(r.created_at, now)} ago`}{r.halt_count ? ` · ${plural(r.halt_count, 'halt')}` : ''}</span>
                  </a>
                </li>
              {/each}
            </ul>
          </nav>

          <section class="panel rview" aria-labelledby="rv-h">
            {#if dError}
              <StatePanel kind="error" compact message="Couldn't load this rollout." onretry={() => rolloutId && loadDetail(rolloutId)} />
            {:else if !detail}
              <div class="lanes-skel">{#each [0, 1, 2] as i (i)}<div class="skel"></div>{/each}</div>
            {:else}
              <header class="rh">
                <div>
                  <h2 id="rv-h"><span class="mono">{detail.patch_kb}</span> {detail.patch_title}</h2>
                  <p class="dim">
                    <Badge kind={detail.state} />
                    {#if detail.current_ring && detail.state !== 'completed'}<span>Current ring: {ringLabel[detail.current_ring]}</span>{/if}
                    <span>Created {dateTime(detail.created_at)}</span>
                  </p>
                </div>
                <div class="ctrls">
                  {#if detail.state === 'draft'}
                    <Button variant="primary" icon="play" kbd="s" loading={acting === 'start'} onclick={() => act('start')}>Start</Button>
                  {:else if detail.state === 'running'}
                    <Button icon="pause" kbd="p" loading={acting === 'pause'} onclick={() => act('pause')}>Pause</Button>
                  {:else if detail.state === 'paused'}
                    <Button variant="primary" icon="play" kbd="p" loading={acting === 'resume'} onclick={() => act('resume')}>Resume</Button>
                  {/if}
                  {#if ['draft', 'paused'].includes(detail.state)}
                    <Button variant="danger-ghost" onclick={() => (confirm = 'cancel')}>Cancel rollout</Button>
                  {/if}
                </div>
              </header>

              {#if detail.state === 'halted'}
                <div class="halt" role="alert">
                  <Icon name="alert" size={18} />
                  <p>{detail.halt_reason ?? 'Rollout halted by the circuit breaker.'}</p>
                  <Button kbd="p" onclick={() => (confirm = 'resume')}>Resume</Button>
                  <Button variant="danger-ghost" onclick={() => (confirm = 'cancel')}>Cancel rollout</Button>
                </div>
              {:else if detail.state === 'completed' && detail.started_at && detail.completed_at}
                <p class="done" role="status"><Icon name="check" size={16} />Completed in {duration((Date.parse(detail.completed_at) - Date.parse(detail.started_at)) / 1000)}. {plural(detail.halt_count, 'halt')}.</p>
              {:else if detail.state === 'cancelled'}
                <p class="cancelled" role="status">This rollout was cancelled. Devices that already installed the patch keep it.</p>
              {:else if detail.state === 'draft'}
                <p class="draftnote">Draft. Rings are assigned. Start deploys to Canary first and halts automatically if a ring's failure rate goes over its limit.</p>
              {/if}

              <RingLanes rollout={detail} />

              <div class="lower">
                <section aria-labelledby="thr-h">
                  <h3 id="thr-h" class="label">Failure thresholds</h3>
                  <form class="thr" onsubmit={(e) => { e.preventDefault(); void saveThresholds(); }}>
                    {#each detail.rings as r (r.ring)}
                      <Input label="{ringLabel[r.ring]} (%)" type="number" min="0" max="100" step="0.5" bind:value={thresholds[r.ring]} disabled={!editable} />
                    {/each}
                    <Button type="submit" size="md" disabled={!editable || !thrDirty} loading={thrBusy}>Save</Button>
                  </form>
                  {#if !editable}<p class="dim small">Thresholds can be edited while the rollout is a draft, paused or halted.</p>{/if}
                  {#if thrError}<p class="err">{thrError}</p>{/if}
                </section>
                <section aria-labelledby="fd-h">
                  <h3 id="fd-h" class="label">Failed devices ({detail.failed_devices.length})</h3>
                  {#if !detail.failed_devices.length}
                    <p class="dim">No failed installs.</p>
                  {:else}
                    <table class="mtable compact">
                      <thead><tr><th>Device</th><th>Ring</th><th>Error</th><th class="num">When</th></tr></thead>
                      <tbody>
                        {#each detail.failed_devices as f (f.device_id)}
                          <tr>
                            <td><a class="mono link" href="/devices/{f.device_id}">{f.hostname}</a></td>
                            <td>{ringLabel[f.ring]}</td>
                            <td class="errtxt" title={f.error}>{f.error}</td>
                            <td class="num dim">{age(f.at, now)}</td>
                          </tr>
                        {/each}
                      </tbody>
                    </table>
                  {/if}
                </section>
              </div>
            {/if}
          </section>
        </div>
      {/if}
    </div>
  </div>
</main>

{#if approving}
  {@const p = approving}
  <Modal title="Approve {p.kb}" onclose={() => (approving = null)} initialFocus=".btn-secondary" describedby="ap-desc">
    <p id="ap-desc">
      Approve {p.kb} for rollout? It deploys to Canary (5% of {plural(p.devices_needing, 'device')}) first and halts automatically if more than 10% of a ring fails.
    </p>
    {#if approveError}<p class="err" role="alert">{approveError}</p>{/if}
    {#snippet footer()}
      <Button onclick={() => (approving = null)}>Cancel</Button>
      <Button variant="primary" loading={approveBusy} onclick={approve}>Approve rollout</Button>
    {/snippet}
  </Modal>
{/if}

{#if confirm && detail}
  <Modal
    title={confirm === 'resume' ? 'Resume anyway?' : 'Cancel this rollout?'}
    onclose={() => (confirm = null)}
    initialFocus=".btn-secondary"
    describedby="cf-desc"
  >
    <p id="cf-desc">
      {#if confirm === 'resume'}
        {#if haltedRing}{plural(haltedRing.failed, 'device')} in {ringLabel[haltedRing.ring]} failed.{/if}
        Resuming re-baselines the circuit breaker for this ring and continues the deployment.
      {:else}
        Remaining rings will not deploy. Devices that already installed {detail.patch_kb} keep it. This can't be undone.
      {/if}
    </p>
    {#snippet footer()}
      <Button onclick={() => (confirm = null)}>{confirm === 'resume' ? 'Keep halted' : 'Keep rollout'}</Button>
      {#if confirm === 'resume'}
        <Button variant="primary" loading={acting === 'resume'} onclick={() => act('resume')}>Resume anyway</Button>
      {:else}
        <Button variant="danger" loading={acting === 'cancel'} onclick={() => act('cancel')}>Cancel rollout</Button>
      {/if}
    {/snippet}
  </Modal>
{/if}

<style>
  .page { flex: 1; min-height: 0; overflow: auto; }
  .inner { max-width: 1280px; margin: 0 auto; padding: 12px 20px 24px; display: flex; flex-direction: column; gap: 16px; }
  .wide { max-width: 360px; }
  .dim { color: var(--fg-muted); }
  .small { font-size: var(--text-xs); }
  .cols { display: grid; grid-template-columns: 280px 1fr; gap: 16px; align-items: start; }
  .rlist ul { list-style: none; margin: 0; padding: 4px; max-height: 70vh; overflow-y: auto; }
  .rlist a { display: flex; flex-direction: column; gap: 2px; padding: 8px 10px; border-radius: var(--radius-sm); text-decoration: none; color: var(--fg); position: relative; }
  .rlist a:hover { background: var(--surface-2); }
  .rlist a.sel { background: var(--accent-soft); }
  .rlist a.sel::before { content: ''; position: absolute; left: 0; top: 6px; bottom: 6px; width: 2px; background: var(--accent); }
  .rt { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .rs { color: var(--fg-muted); font-size: var(--text-xs); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .rm { color: var(--fg-subtle-text); font-size: var(--text-2xs); }
  .hint { margin-left: auto; display: inline-flex; gap: 2px; }
  .rview { padding: 16px 18px; display: flex; flex-direction: column; gap: 18px; min-width: 0; }
  .rh { display: flex; align-items: flex-start; gap: 12px; }
  .rh h2 { font-size: var(--text-lg); font-weight: 600; margin: 0 0 6px; }
  .rh p { display: flex; gap: 10px; align-items: center; margin: 0; font-size: var(--text-xs); flex-wrap: wrap; }
  .ctrls { margin-left: auto; display: flex; gap: 8px; }
  .halt { display: flex; align-items: center; gap: 10px; padding: 10px 12px; background: var(--crit-soft); color: var(--crit-fg); border-radius: var(--radius-sm); border: 1px solid color-mix(in srgb, var(--crit) 35%, transparent); }
  .halt p { margin: 0; flex: 1; font-weight: 500; color: var(--fg); }
  .done { display: flex; align-items: center; gap: 8px; margin: 0; color: var(--ok-fg); font-weight: 500; }
  .cancelled, .draftnote { margin: 0; color: var(--fg-muted); }
  .lower { display: grid; grid-template-columns: 1fr 1.4fr; gap: 24px; border-top: 1px solid var(--line); padding-top: 16px; }
  .lower h3 { margin: 0 0 8px; }
  .thr { display: grid; grid-template-columns: repeat(3, 1fr) auto; gap: 8px; align-items: end; }
  .err { color: var(--crit-fg); font-size: var(--text-xs); margin: 6px 0 0; }
  .errtxt { color: var(--crit-fg); white-space: normal !important; line-height: 1.35; padding-top: 6px !important; padding-bottom: 6px !important; }
  .lanes-skel { display: flex; flex-direction: column; gap: 14px; padding: 16px; }
  .lanes-skel .skel { height: 28px; }
  @media (max-width: 1100px) { .cols, .lower { grid-template-columns: 1fr; } }
</style>
