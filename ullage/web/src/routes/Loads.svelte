<script lang="ts">
  import { api, ApiError, reason, unwrap } from '../lib/api/client';
  import type { Load, LoadDetail, LoadPage, LoadStatus } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { lookups } from '../lib/stores/lookups.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { router } from '../lib/router.svelte';
  import { cents, dayHm, gal, hm, int, micros4, perGal, statusLabel } from '../lib/format';
  import { rowNav, isTyping } from '../lib/components/rowNav';
  import Button from '../lib/components/Button.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorPanel from '../lib/components/ErrorPanel.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import StatusPill from '../lib/components/StatusPill.svelte';
  import ProductChip from '../lib/components/ProductChip.svelte';

  type Filter = 'all' | LoadStatus;
  const FILTERS: Filter[] = ['all', 'planned', 'dispatched', 'loaded', 'delivered'];
  const NEXT: Record<LoadStatus, Exclude<LoadStatus, 'planned'> | null> = {
    planned: 'dispatched',
    dispatched: 'loaded',
    loaded: 'delivered',
    delivered: null,
  };

  let filter = $state<Filter>((router.query.get('status') as Filter) || 'all');
  let items = $state<Load[]>([]);
  let cursor = $state<string | null>(null);
  let loadingMore = $state(false);
  let focused = $state(0);
  let openId = $state<number | null>(null);
  let confirm = $state<Load | null>(null);
  let advancing = $state<number | null>(null);

  const page = new Resource<LoadPage>(async () => {
    const r = await unwrap(api.GET('/api/loads', { params: { query: { status: filter === 'all' ? undefined : filter, limit: 100 } } }));
    items = r.items;
    cursor = r.next_cursor;
    return r;
  });
  const detail = new Resource<LoadDetail>(() => unwrap(api.GET('/api/loads/{loadId}', { params: { path: { loadId: openId ?? 0 } } })));

  $effect(() => {
    void [filter, session.epoch];
    router.setQuery({ status: filter === 'all' ? null : filter });
    focused = 0;
    void page.load();
  });
  $effect(() => {
    if (openId != null) void detail.load();
  });
  $effect(() => {
    void lookups.loadTrucks().catch(() => {});
  });

  async function more() {
    if (!cursor) return;
    loadingMore = true;
    try {
      const r = await unwrap(api.GET('/api/loads', { params: { query: { status: filter === 'all' ? undefined : filter, limit: 100, cursor } } }));
      items = [...items, ...r.items];
      cursor = r.next_cursor;
    } catch (e) {
      toasts.error(`Couldn't load more. ${reason(e)}`);
    } finally {
      loadingMore = false;
    }
  }

  function truckCode(id: number | null) {
    if (id == null) return 'n/a';
    return lookups.trucks.find((t) => t.id === id)?.code ?? `T-${String(id).padStart(2, '0')}`;
  }

  function requestAdvance(l: Load) {
    const to = NEXT[l.status];
    if (!to) {
      toasts.info(`${l.code} is already delivered.`);
      return;
    }
    if (to === 'delivered') confirm = l;
    else void advance(l, to);
  }

  async function advance(l: Load, to: Exclude<LoadStatus, 'planned'>) {
    confirm = null;
    advancing = l.id;
    try {
      const d = await unwrap(api.POST('/api/loads/{loadId}/advance', { params: { path: { loadId: l.id } }, body: { to, version: l.version } }));
      items = items.map((x) => (x.id === l.id ? d.load : x));
      if (openId === l.id) detail.set(d);
      if (to === 'delivered') {
        toasts.success(`${l.code} delivered. Tank levels updated.`);
        session.bump();
      } else toasts.success(`${l.code} is now ${statusLabel(d.load.status)}`);
      void page.load();
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) toasts.error(e.message || `${l.code} can't move to ${statusLabel(to)} before it is ${statusLabel(l.status === 'planned' ? 'dispatched' : 'loaded')}.`);
      else toasts.error(`${l.code} wasn't advanced. ${reason(e)}`);
    } finally {
      advancing = null;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (isTyping(e) || e.metaKey || e.ctrlKey || e.altKey || document.querySelector('[aria-modal="true"]')) return;
    const n = Number(e.key);
    if (n >= 1 && n <= 5) {
      filter = FILTERS[n - 1]!;
      return;
    }
    if (e.key === 'a') {
      const l = openId != null ? items.find((x) => x.id === openId) : items[focused];
      if (l) requestAdvance(l);
    }
  }

  const counts = $derived(page.data?.counts);
  const openLoad = $derived(detail.data?.load ?? items.find((x) => x.id === openId) ?? null);
</script>

<svelte:window {onkeydown} />

<div class="flex flex-col gap-3 p-4">
  <div class="flex flex-wrap items-center gap-3">
    <h1 class="mr-2 text-lg font-[650]">Loads</h1>
    <div class="flex gap-1" role="group" aria-label="Filter by status">
      {#each FILTERS as f, i (f)}
        <button type="button" class="u-chip h-7 px-2.5" aria-pressed={filter === f} onclick={() => (filter = f)} title="Key {i + 1}">
          {f === 'all' ? 'All' : statusLabel(f)}
          <span class="num">{counts ? counts[f] : ''}</span>
        </button>
      {/each}
    </div>
    <div class="flex-1"></div>
    <p class="text-xs text-ink-3"><span class="num">↑ ↓</span> rows · Enter details · a advance · 1 to 5 filter</p>
  </div>

  {#if page.error}
    <ErrorPanel message="Couldn't load loads. {page.error}" onretry={() => page.load()} />
  {:else}
    <div class="u-card overflow-hidden">
      {#if page.data && items.length === 0 && !page.loading}
        {#if filter === 'all'}
          <EmptyState message="No loads yet. Place suggested loads on the Dispatch Board.">
            {#snippet action()}<Button variant="primary" onclick={() => router.go('/dispatch')}>Open Dispatch</Button>{/snippet}
          </EmptyState>
        {:else}
          <EmptyState message="No {filter} loads.">
            {#snippet action()}<Button onclick={() => (filter = 'all')}>Show all loads</Button>{/snippet}
          </EmptyState>
        {/if}
      {:else}
        <table class="u-table" aria-label="Loads" aria-busy={page.loading}>
          <thead>
            <tr>
              <th scope="col">Load</th>
              <th scope="col">Status</th>
              <th scope="col">Product</th>
              <th scope="col">Terminal → Site(s)</th>
              <th scope="col">Truck</th>
              <th scope="col">Start</th>
              <th scope="col" class="r">Gallons</th>
              <th scope="col" class="r">Landed $/gal</th>
              <th scope="col" class="r">Total</th>
              <th scope="col"><span class="sr-only">Action</span></th>
            </tr>
          </thead>
          <tbody use:rowNav={{ onEnter: (i) => (openId = items[i]?.id ?? null), onFocus: (i) => (focused = i) }}>
            {#if page.loading && !page.data}
              <SkeletonRows rows={8} cols={10} />
            {:else}
              {#each items as l, i (l.id)}
                <tr data-row tabindex="-1" aria-selected={openId === l.id || (openId == null && focused === i)} onclick={() => { focused = i; openId = l.id; }}>
                  <td class="num font-semibold">{l.code}</td>
                  <td><StatusPill status={l.status} /></td>
                  <td><ProductChip code={l.product.code} name={l.product.name} /></td>
                  <td><span class="text-ink-2">{l.terminal.name}</span> → {l.drops.map((d) => d.site.name).join(', ')}</td>
                  <td class="num">{truckCode(l.truck_id)}</td>
                  <td class="num">{l.start_at ? dayHm(l.start_at) : 'unassigned'}</td>
                  <td class="r num">{int(l.gallons)}</td>
                  <td class="r num">{micros4(l.landed_micros)}</td>
                  <td class="r num">{cents(l.total_cents)}</td>
                  <td class="r">
                    {#if NEXT[l.status]}
                      <Button size="sm" variant="ghost" loading={advancing === l.id} onclick={(e) => { e.stopPropagation(); requestAdvance(l); }}>
                        Advance<span class="sr-only"> {l.code} to {statusLabel(NEXT[l.status] ?? '')}</span>
                      </Button>
                    {/if}
                  </td>
                </tr>
              {/each}
            {/if}
          </tbody>
        </table>
        {#if cursor}
          <div class="border-t border-line p-2 text-center"><Button size="sm" loading={loadingMore} onclick={more}>Load more</Button></div>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<Drawer open={openId != null} title={openLoad ? `${openLoad.code}` : 'Load'} onclose={() => (openId = null)}>
  {#snippet subtitle()}
    {#if openLoad}<span class="flex items-center gap-2 text-xs"><StatusPill status={openLoad.status} /><ProductChip code={openLoad.product.code} name={openLoad.product.name} /><span class="text-ink-3">{openLoad.terminal.name} · {openLoad.supplier.name}</span></span>{/if}
  {/snippet}
  {#if detail.loading && !detail.data}
    <div class="flex flex-col gap-3" aria-busy="true">{#each [0, 1, 2] as i (i)}<span class="u-skel h-16! w-full"></span>{/each}</div>
  {:else if detail.error}
    <ErrorPanel message="Couldn't load this load. {detail.error}" onretry={() => detail.load()} />
  {:else if detail.data}
    {@const d = detail.data}
    <h3 class="u-section-h mt-0">Sites</h3>
    <ul class="flex flex-col gap-1">
      {#each d.load.drops as drop (drop.seq)}
        <li class="flex justify-between"><span>{drop.seq}. {drop.site.name} <span class="text-ink-3">· {drop.site.city}</span></span><span class="num">{gal(drop.gallons)}</span></li>
      {/each}
    </ul>
    <h3 class="u-section-h">Compartments</h3>
    <table class="u-table">
      <thead><tr><th scope="col">Comp</th><th scope="col">Site</th><th scope="col" class="r">Gallons</th></tr></thead>
      <tbody>
        {#each d.load.compartments as c (c.position)}
          <tr><td class="num">{c.position}</td><td>{d.load.drops.find((x) => x.site.id === c.site_id)?.site.name ?? c.site_id}</td><td class="r num">{int(c.gallons)}</td></tr>
        {/each}
      </tbody>
    </table>
    <h3 class="u-section-h">Cost</h3>
    <table class="u-table">
      <thead><tr><th scope="col">Part</th><th scope="col" class="r">$/gal</th><th scope="col" class="r">Total</th></tr></thead>
      <tbody>
        <tr><td>Rack</td><td class="r num">{micros4(d.cost.rack_micros)}</td><td class="r num">{cents(d.cost.rack_cents)}</td></tr>
        <tr><td>Freight</td><td class="r num">{micros4(d.cost.freight_micros)}</td><td class="r num">{cents(d.cost.freight_cents)}</td></tr>
        <tr><td>Tax</td><td class="r num">{micros4(d.cost.tax_micros)}</td><td class="r num">{cents(d.cost.tax_cents)}</td></tr>
        <tr class="font-semibold"><td>Landed</td><td class="r num">{perGal(d.cost.landed_micros)}</td><td class="r num">{cents(d.cost.total_cents)}</td></tr>
      </tbody>
    </table>
    <h3 class="u-section-h">Status timeline</h3>
    <ol class="relative ml-1.5 flex flex-col gap-3 border-l border-line-strong pl-4">
      {#each d.events as ev (ev.id)}
        <li class="relative">
          <span class="absolute -left-[21px] top-1 h-2.5 w-2.5 rounded-full border-2 border-surface bg-accent" aria-hidden="true"></span>
          <p class="font-medium">{statusLabel(ev.to_status)}</p>
          <p class="text-xs text-ink-3"><span class="num">{dayHm(ev.at)}</span> · {ev.user_name ?? 'Simulator'}</p>
        </li>
      {/each}
      {#if NEXT[d.load.status]}
        <li class="relative text-ink-3">
          <span class="absolute -left-[21px] top-1 h-2.5 w-2.5 rounded-full border-2 border-dashed border-line-strong bg-surface" aria-hidden="true"></span>
          <p>Next: {statusLabel(NEXT[d.load.status] ?? '')}</p>
        </li>
      {/if}
    </ol>
    {#if d.load.truck_id != null}
      <p class="mt-4 text-xs text-ink-3">Truck <span class="num">{truckCode(d.load.truck_id)}</span>, <span class="num">{hm(d.load.start_at)}–{hm(d.load.end_at)}</span></p>
    {/if}
  {/if}
  {#snippet footer()}
    <Button onclick={() => (openId = null)}>Close</Button>
    {#if openLoad && NEXT[openLoad.status]}
      <Button variant="primary" loading={advancing === openLoad.id} onclick={() => openLoad && requestAdvance(openLoad)}>Advance to {statusLabel(NEXT[openLoad.status] ?? '')}</Button>
    {/if}
  {/snippet}
</Drawer>

<Modal open={confirm != null} title="Mark {confirm?.code ?? ''} delivered?" onclose={() => (confirm = null)}>
  <p>Mark {confirm?.code} delivered? <span class="num">{gal(confirm?.gallons)}</span> will be added to inventory.</p>
  {#snippet footer()}
    <Button onclick={() => (confirm = null)}>Cancel</Button>
    <Button variant="primary" onclick={() => confirm && advance(confirm, 'delivered')}>Mark delivered</Button>
  {/snippet}
</Modal>
