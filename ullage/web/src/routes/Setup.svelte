<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, reason, unwrap } from '../lib/api/client';
  import type { RackPrice } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { lookups } from '../lib/stores/lookups.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { router } from '../lib/router.svelte';
  import { dateLabel, dayShort, dayHm, gal, hm, int, dur } from '../lib/format';
  import { isTyping } from '../lib/components/rowNav';
  import Button from '../lib/components/Button.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Tabs from '../lib/components/Tabs.svelte';
  import ErrorPanel from '../lib/components/ErrorPanel.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import ProductChip from '../lib/components/ProductChip.svelte';
  import InlinePrice from '../lib/components/InlinePrice.svelte';

  type Tab = 'sites' | 'terminals' | 'trucks' | 'prices';
  let tab = $state<Tab>((router.query.get('tab') as Tab) || 'sites');
  let stepping = $state<number | null>(null);
  let resetting = $state(false);
  let confirmReset = $state(false);
  let simError = $state<string | null>(null);
  let lastAction = $state<(() => void) | null>(null);

  let refs = $state<Record<Exclude<Tab, 'prices'>, { loading: boolean; error: string | null }>>({
    sites: { loading: true, error: null },
    terminals: { loading: true, error: null },
    trucks: { loading: true, error: null },
  });
  const prices = new Resource<{ date: string; items: RackPrice[] }>(() => unwrap(api.GET('/api/rack-prices')));

  async function loadRef(k: Exclude<Tab, 'prices'>, force = false) {
    refs[k] = { loading: true, error: null };
    try {
      if (k === 'sites') await lookups.loadSites(force);
      else if (k === 'terminals') await lookups.loadTerminals(force);
      else await lookups.loadTrucks(force);
      refs[k] = { loading: false, error: null };
    } catch (e) {
      refs[k] = { loading: false, error: reason(e) };
    }
  }

  onMount(() => {
    void session.refreshClock();
    void lookups.loadProducts().catch(() => {});
  });
  $effect(() => {
    void session.epoch;
    void loadRef('sites', true);
    void loadRef('terminals', true);
    void loadRef('trucks', true);
    void prices.load();
  });
  $effect(() => {
    router.setQuery({ tab: tab === 'sites' ? null : tab });
  });

  async function step(hours: number) {
    if (stepping != null || resetting) return;
    stepping = hours;
    simError = null;
    try {
      const c = await unwrap(api.POST('/api/sim/step', { body: { hours } }));
      session.bump(c);
      const n = c.last_step?.deliveries_landed ?? 0;
      toasts.success(`Advanced ${hours} h. ${n} ${n === 1 ? 'delivery' : 'deliveries'} landed.`);
    } catch (e) {
      simError = reason(e);
      lastAction = () => void step(hours);
    } finally {
      stepping = null;
    }
  }
  async function reset() {
    confirmReset = false;
    resetting = true;
    simError = null;
    try {
      const c = await unwrap(api.POST('/api/sim/reset', { body: {} }));
      session.bump(c);
      toasts.success(`Simulation reset to seed ${c.seed}.`);
    } catch (e) {
      simError = reason(e);
      lastAction = () => void reset();
    } finally {
      resetting = false;
    }
  }

  async function savePrice(p: RackPrice, m: number): Promise<string | null> {
    try {
      const u = await unwrap(api.PATCH('/api/rack-prices/{priceId}', { params: { path: { priceId: p.id } }, body: { price_micros: m } }));
      if (prices.data) prices.data.items = prices.data.items.map((x) => (x.id === p.id ? u : x));
      toasts.success('Rack price saved. Best Buy rankings updated.');
      return null;
    } catch (e) {
      const msg = e instanceof ApiError ? (e.fieldErrors('price_micros')[0] ?? e.message) : reason(e);
      toasts.error(`Rack price not saved. ${msg}`);
      return msg;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (isTyping(e) || e.metaKey || e.ctrlKey || e.altKey || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === '+' || e.key === '=') {
      e.preventDefault();
      void step(1);
    } else if (e.key === '^' || (e.shiftKey && e.code === 'Digit6')) {
      e.preventDefault();
      void step(6);
    }
  }

  const clock = $derived(session.clock);
  const sortedPrices = $derived(
    [...(prices.data?.items ?? [])].sort(
      (a, b) => a.product_id - b.product_id || lookups.terminalName(a.terminal_id).localeCompare(lookups.terminalName(b.terminal_id)),
    ),
  );
  const productOf = (id: number) => lookups.product(id);
</script>

<svelte:window {onkeydown} />

<div class="flex flex-col gap-3 p-4">
  <h1 class="text-lg font-[650]">Simulator & Setup</h1>

  <section class="u-card flex flex-wrap items-center gap-8 p-5" aria-labelledby="sim-h">
    <div class="flex flex-col gap-1">
      <h2 id="sim-h" class="text-xs font-semibold uppercase tracking-wider text-ink-3">Simulator</h2>
      <p class="num text-[28px] leading-9 font-semibold tracking-tight" aria-live="polite" data-testid="setup-clock">
        {#if clock}{dayShort(clock.now)} {hm(clock.now)}{:else}<span class="u-skel h-7! w-56"></span>{/if}
      </p>
      {#if clock}<p class="num text-xs text-ink-3">seed {clock.seed} · {clock.step_count} h stepped · plan window {hm(clock.plan_window.from)} → {hm(clock.plan_window.to)}</p>{/if}
    </div>
    <div class="flex items-center gap-2">
      <Button variant="primary" loading={stepping === 1} onclick={() => step(1)} title="Key +">+1 h</Button>
      <Button variant="primary" loading={stepping === 6} onclick={() => step(6)} title="Key Shift+6">+6 h</Button>
      <Button variant="danger" loading={resetting} onclick={() => (confirmReset = true)}>Reset seed</Button>
    </div>
    <div class="min-w-64 flex-1 rounded-md bg-surface-2 px-4 py-3 text-sm">
      <h3 class="mb-1 text-xs font-semibold text-ink-2">Last step</h3>
      {#if clock?.last_step}
        {@const s = clock.last_step}
        <p class="num text-xs text-ink-3">{dayHm(s.from)} → {hm(s.to)} ({dur((Date.parse(s.to) - Date.parse(s.from)) / 60000)})</p>
        <p class="mt-1 text-ink">
          {s.deliveries_landed} {s.deliveries_landed === 1 ? 'delivery' : 'deliveries'} landed, {s.tanks_below_safety} {s.tanks_below_safety === 1 ? 'tank' : 'tanks'} below safety{#if s.tanks_run_dry}, <b class="text-danger-ink">{s.tanks_run_dry} run dry</b>{/if}, {s.rack_prices_changed} rack prices changed.
        </p>
      {:else}
        <p class="text-ink-2">No steps since the last reset. Use +1 h or +6 h to advance the clock.</p>
      {/if}
    </div>
    {#if simError}
      <div class="w-full"><ErrorPanel message="Couldn't step the simulator. {simError}" onretry={() => lastAction?.()} /></div>
    {/if}
  </section>

  <section class="u-card px-4 pb-4">
    <Tabs
      label="Reference data"
      idPrefix="setup"
      bind:value={tab}
      tabs={[
        { value: 'sites', label: 'Sites', count: lookups.sites.length },
        { value: 'terminals', label: 'Terminals', count: lookups.terminals.length },
        { value: 'trucks', label: 'Trucks', count: lookups.trucks.length },
        { value: 'prices', label: prices.data ? `Rack prices (${dateLabel(prices.data.date)})` : 'Rack prices (today)' },
      ]}
    />
    <div role="tabpanel" id="setup-panel-{tab}" aria-labelledby="setup-tab-{tab}" tabindex="0" class="pt-3">
      {#if tab === 'sites'}
        {#if refs.sites.error}
          <ErrorPanel message="Couldn't load sites. {refs.sites.error}" onretry={() => loadRef('sites', true)} />
        {:else if !refs.sites.loading && lookups.sites.length === 0}
          <EmptyState compact message="Nothing here yet. Reset the seed to load demo data." />
        {:else}
          <table class="u-table" aria-label="Sites" aria-busy={refs.sites.loading}>
            <thead><tr><th scope="col">Code</th><th scope="col">Site</th><th scope="col">City</th><th scope="col">Tanks</th><th scope="col" class="r">Lat, lon</th></tr></thead>
            <tbody>
              {#if refs.sites.loading && !lookups.sites.length}<SkeletonRows cols={5} />{:else}
                {#each lookups.sites as s (s.id)}
                  <tr>
                    <td class="num">{s.code}</td>
                    <td class="font-medium">{s.name}</td>
                    <td class="text-ink-2">{s.city}</td>
                    <td>
                      <span class="flex flex-wrap gap-x-3 gap-y-1">
                        {#each s.tanks as t (t.id)}
                          {@const p = productOf(t.product_id)}
                          <span class="flex items-center gap-1.5 text-xs">{#if p}<ProductChip code={p.code} short />{/if}<span class="num text-ink-2">{int(t.capacity_gal)}</span></span>
                        {/each}
                      </span>
                    </td>
                    <td class="r num text-xs text-ink-2">{s.lat.toFixed(3)}, {s.lon.toFixed(3)}</td>
                  </tr>
                {/each}
              {/if}
            </tbody>
          </table>
        {/if}
      {:else if tab === 'terminals'}
        {#if refs.terminals.error}
          <ErrorPanel message="Couldn't load terminals. {refs.terminals.error}" onretry={() => loadRef('terminals', true)} />
        {:else if !refs.terminals.loading && lookups.terminals.length === 0}
          <EmptyState compact message="Nothing here yet. Reset the seed to load demo data." />
        {:else}
          <table class="u-table" aria-label="Terminals and contracts" aria-busy={refs.terminals.loading}>
            <thead><tr><th scope="col">Terminal</th><th scope="col">Supplier</th><th scope="col">Product</th><th scope="col">Period</th><th scope="col" class="r">Allocation</th><th scope="col" class="r">Remaining</th></tr></thead>
            <tbody>
              {#if refs.terminals.loading && !lookups.terminals.length}<SkeletonRows cols={6} />{:else}
                {#each lookups.terminals as t (t.id)}
                  {#if t.contracts.length === 0}
                    <tr><td class="font-medium">{t.name} <span class="text-xs text-ink-3">{t.city}</span></td><td colspan="5" class="text-ink-3">No contracts</td></tr>
                  {/if}
                  {#each t.contracts as c, ci (c.id)}
                    {@const p = productOf(c.product_id)}
                    <tr>
                      <td>{#if ci === 0}<span class="font-medium">{t.name}</span> <span class="text-xs text-ink-3">{t.city}</span>{/if}</td>
                      <td>{c.supplier.name}</td>
                      <td>{#if p}<ProductChip code={p.code} name={p.name} />{:else}{c.product_id}{/if}</td>
                      <td class="num text-xs text-ink-2">{dateLabel(c.period_start)} – {dateLabel(c.period_end)}</td>
                      <td class="r num">{gal(c.allocation_gal)}</td>
                      <td class="r num {c.allocation_remaining_gal <= 0 ? 'font-semibold text-danger-ink' : ''}">{gal(c.allocation_remaining_gal)}</td>
                    </tr>
                  {/each}
                {/each}
              {/if}
            </tbody>
          </table>
        {/if}
      {:else if tab === 'trucks'}
        {#if refs.trucks.error}
          <ErrorPanel message="Couldn't load trucks. {refs.trucks.error}" onretry={() => loadRef('trucks', true)} />
        {:else if !refs.trucks.loading && lookups.trucks.length === 0}
          <EmptyState compact message="Nothing here yet. Reset the seed to load demo data." />
        {:else}
          <table class="u-table" aria-label="Trucks" aria-busy={refs.trucks.loading}>
            <thead><tr><th scope="col">Truck</th><th scope="col" class="r">Capacity</th><th scope="col">Compartments</th><th scope="col">Driver</th><th scope="col">Shift today</th><th scope="col" class="r">Limit / legal max</th></tr></thead>
            <tbody>
              {#if refs.trucks.loading && !lookups.trucks.length}<SkeletonRows cols={6} />{:else}
                {#each lookups.trucks as t (t.id)}
                  <tr>
                    <td class="num font-semibold">{t.code}</td>
                    <td class="r num">{gal(t.capacity_gal)}</td>
                    <td class="num text-xs text-ink-2">{t.compartments.map((c) => int(c.capacity_gal)).join(' · ')}</td>
                    <td>{t.shift?.driver_name ?? 'n/a'}</td>
                    <td class="num">{t.shift ? `${hm(t.shift.starts_at)}–${hm(t.shift.ends_at)}` : 'No shift'}</td>
                    <td class="r num text-ink-2">{t.shift ? `${dur(t.shift.limit_minutes)} / ${dur(t.shift.legal_max_minutes)}` : 'n/a'}</td>
                  </tr>
                {/each}
              {/if}
            </tbody>
          </table>
        {/if}
      {:else}
        {#if prices.error}
          <ErrorPanel message="Couldn't load rack prices. {prices.error}" onretry={() => prices.load()} />
        {:else if prices.data && prices.data.items.length === 0}
          <EmptyState compact message="Nothing here yet. Reset the seed to load demo data." />
        {:else}
          <p class="mb-2 text-xs text-ink-3">Click a price (or focus it and press Enter) to edit. Enter saves, Esc reverts. Prices have 4 decimals.</p>
          <table class="u-table" aria-label="Rack prices today" aria-busy={prices.loading}>
            <thead><tr><th scope="col">Product</th><th scope="col">Terminal</th><th scope="col">Supplier</th><th scope="col" class="r">Rack $/gal</th><th scope="col" class="r">Updated</th></tr></thead>
            <tbody>
              {#if prices.loading && !prices.data}<SkeletonRows cols={5} />{:else}
                {#each sortedPrices as p (p.id)}
                  {@const prod = productOf(p.product_id)}
                  <tr>
                    <td>{#if prod}<ProductChip code={prod.code} name={prod.name} />{:else}{p.product_id}{/if}</td>
                    <td>{lookups.terminalName(p.terminal_id)}</td>
                    <td class="text-ink-2">{lookups.supplierName(p.supplier_id)}</td>
                    <td class="r"><InlinePrice micros={p.price_micros} label="Rack price {lookups.terminalName(p.terminal_id)} {lookups.supplierName(p.supplier_id)} {prod?.name ?? ''}" onsave={(m) => savePrice(p, m)} /></td>
                    <td class="r num text-xs text-ink-3">{hm(p.updated_at)}</td>
                  </tr>
                {/each}
              {/if}
            </tbody>
          </table>
        {/if}
      {/if}
    </div>
  </section>
</div>

<Modal open={confirmReset} title="Reset the simulation?" onclose={() => (confirmReset = false)}>
  <p>Reset the simulation to the seed data? Loads and readings will be replaced.</p>
  {#snippet footer()}
    <Button onclick={() => (confirmReset = false)}>Cancel</Button>
    <Button variant="danger" onclick={reset}>Reset seed</Button>
  {/snippet}
</Modal>
