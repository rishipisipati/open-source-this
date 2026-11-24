<script lang="ts">
  import { api, unwrap } from '../lib/api/client';
  import type { InventoryResponse, InventoryRow, ProductCode } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { router } from '../lib/router.svelte';
  import { gal, hm, int } from '../lib/format';
  import { rowNav, isTyping } from '../lib/components/rowNav';
  import Segmented from '../lib/components/Segmented.svelte';
  import Select from '../lib/components/Select.svelte';
  import Button from '../lib/components/Button.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorPanel from '../lib/components/ErrorPanel.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import TankGauge from '../lib/components/TankGauge.svelte';
  import RunoutBadge from '../lib/components/RunoutBadge.svelte';
  import ProductChip from '../lib/components/ProductChip.svelte';
  import Sparkline from '../lib/components/Sparkline.svelte';
  import SortHeader from '../lib/components/SortHeader.svelte';
  import SiteDrawer from './SiteDrawer.svelte';

  type Sort = 'urgency' | 'site' | 'product' | 'gallons' | 'fill';
  type ProductFilter = 'all' | ProductCode;

  let product = $state<ProductFilter>((router.query.get('product') as ProductFilter) || 'all');
  let reorderOnly = $state(router.query.get('reorder') === '1');
  let q = $state(router.query.get('q') ?? '');
  let qDebounced = $state(router.query.get('q') ?? '');
  let sort = $state<Sort>((router.query.get('sort') as Sort) || 'urgency');
  let open = $state<{ site: number; tank: number } | null>(null);
  let selected = $state<number | null>(null);

  const res = new Resource<InventoryResponse>(() =>
    unwrap(
      api.GET('/api/inventory', {
        params: {
          query: {
            product: product === 'all' ? undefined : product,
            reorder_only: reorderOnly || undefined,
            q: qDebounced.trim() || undefined,
            sort,
          },
        },
      }),
    ),
  );

  $effect(() => {
    const t = setTimeout(() => (qDebounced = q), 200);
    return () => clearTimeout(t);
  });

  $effect(() => {
    // refetch on filter change or sim step
    void [product, reorderOnly, qDebounced, sort, session.epoch];
    router.setQuery({ product: product === 'all' ? null : product, reorder: reorderOnly ? '1' : null, q: qDebounced || null, sort: sort === 'urgency' ? null : sort });
    void res.load();
  });

  const filtered = $derived(product !== 'all' || reorderOnly || qDebounced.trim() !== '');
  const rows = $derived(res.data?.rows ?? []);

  function sparkLabel(r: InventoryRow) {
    const h = r.sparkline.history;
    if (h.length < 2) return 'No readings in the last 48 hours';
    const a = h[0] as number;
    const b = h[h.length - 1] as number;
    const trend = b < a ? 'falling' : b > a ? 'rising' : 'flat';
    return `Last 48 hours, ${trend}, ${gal(a)} to ${gal(b)}`;
  }
  function windowText(r: InventoryRow) {
    const w = r.reorder_window;
    if (w.open_now) return w.closes_at ? `Open now to ${hm(w.closes_at)}` : 'Open now';
    if (!w.opens_at) return 'n/a';
    return `${hm(w.opens_at)} to ${w.closes_at ? hm(w.closes_at) : 'n/a'}`;
  }
  function clearFilters() {
    product = 'all';
    reorderOnly = false;
    q = '';
    qDebounced = '';
  }
  function openRow(i: number) {
    const r = rows[i];
    if (r) {
      selected = r.tank_id;
      open = { site: r.site.id, tank: r.tank_id };
    }
  }
  function onkeydown(e: KeyboardEvent) {
    if (isTyping(e) || e.metaKey || e.ctrlKey || e.altKey || document.querySelector('[aria-modal="true"]')) return;
    const map: Record<string, ProductFilter> = { '0': 'all', '1': 'regular', '2': 'premium', '3': 'diesel' };
    const m = map[e.key];
    if (m) product = m;
    else if (e.key === 'r') reorderOnly = !reorderOnly;
  }
</script>

<svelte:window {onkeydown} />

<div class="flex flex-col gap-3 p-4">
  <div class="flex flex-wrap items-center gap-3">
    <h1 class="mr-2 text-lg font-[650]">Inventory</h1>
    <div class="relative">
      <label for="inv-search" class="sr-only">Search sites</label>
      <input id="inv-search" data-search class="u-input w-60 pl-8" placeholder="Search site, code or city" bind:value={q} />
      <svg class="pointer-events-none absolute left-2.5 top-2.5 text-ink-3" width="13" height="13" viewBox="0 0 16 16" aria-hidden="true"><circle cx="7" cy="7" r="5" fill="none" stroke="currentColor" stroke-width="1.6" /><path d="M11 11l3.5 3.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" /></svg>
    </div>
    <Segmented
      label="Product"
      bind:value={product}
      options={[
        { value: 'all', label: 'All' },
        { value: 'regular', label: 'Regular', swatch: 'regular' },
        { value: 'premium', label: 'Premium', swatch: 'premium' },
        { value: 'diesel', label: 'Diesel', swatch: 'diesel' },
      ]}
    />
    <label class="flex items-center gap-2 text-sm text-ink-2">
      <input type="checkbox" class="h-4 w-4 accent-[var(--u-accent)]" bind:checked={reorderOnly} />
      Show only reorder window
    </label>
    <div class="flex-1"></div>
    <Select
      label="Sort"
      hideLabel
      bind:value={sort}
      options={[
        { value: 'urgency', label: 'Sort: Urgency' },
        { value: 'site', label: 'Sort: Site' },
        { value: 'product', label: 'Sort: Product' },
        { value: 'gallons', label: 'Sort: Gallons' },
        { value: 'fill', label: 'Sort: % full' },
      ]}
    />
  </div>

  {#if res.data}
    <ul class="flex gap-3" aria-label="Summary">
      <li class="u-card flex items-center gap-3 px-4 py-2.5">
        <span class="h-2 w-2 rounded-full bg-danger" aria-hidden="true"></span><span class="text-ink-2">Runout &lt; 12 h</span><b class="num text-base">{res.data.summary.runout_lt_12h}</b>
      </li>
      <li class="u-card flex items-center gap-3 px-4 py-2.5">
        <span class="h-2 w-2 rounded-full bg-warn" aria-hidden="true"></span><span class="text-ink-2">In reorder window</span><b class="num text-base">{res.data.summary.in_reorder_window}</b>
      </li>
      <li class="u-card flex items-center gap-3 px-4 py-2.5">
        <span class="h-2 w-2 rounded-full bg-ok" aria-hidden="true"></span><span class="text-ink-2">Healthy</span><b class="num text-base">{res.data.summary.healthy}</b>
      </li>
      <li class="ml-auto self-center text-xs text-ink-3">as of <span class="num">{hm(res.data.as_of)}</span> sim</li>
    </ul>
  {/if}

  {#if res.error}
    <ErrorPanel message="Couldn't load inventory. {res.error}" onretry={() => res.load()} />
  {:else}
    <div class="u-card overflow-hidden">
      {#if res.data && rows.length === 0 && !res.loading}
        {#if filtered}
          <EmptyState message="No tanks match these filters.">
            {#snippet action()}<Button onclick={clearFilters}>Clear filters</Button>{/snippet}
          </EmptyState>
        {:else}
          <EmptyState message="No tank readings yet. Open Setup and step the simulator to generate readings.">
            {#snippet action()}<Button variant="primary" onclick={() => router.go('/setup')}>Go to Setup</Button>{/snippet}
          </EmptyState>
        {/if}
      {:else}
        <table class="u-table" aria-busy={res.loading} aria-label="Tanks by {sort === 'fill' ? '% full' : sort}">
          <thead>
            <tr>
              <SortHeader label="Site" active={sort === 'site'} onsort={() => (sort = 'site')} />
              <SortHeader label="Product" active={sort === 'product'} onsort={() => (sort = 'product')} />
              <SortHeader label="Gallons" align="right" active={sort === 'gallons'} onsort={() => (sort = 'gallons')} />
              <SortHeader label="% full" active={sort === 'fill'} onsort={() => (sort = 'fill')} />
              <SortHeader label="Hours to runout" active={sort === 'urgency'} onsort={() => (sort = 'urgency')} />
              <th scope="col">Reorder window</th>
              <th scope="col">Last 48 h + forecast</th>
            </tr>
          </thead>
          <tbody use:rowNav={{ onEnter: openRow }}>
            {#if res.loading && !res.data}
              <SkeletonRows rows={10} cols={7} />
            {:else}
              {#each rows as r, i (r.tank_id)}
                <tr data-row tabindex="-1" aria-selected={selected === r.tank_id} onclick={() => openRow(i)}>
                  <td>
                    <span class="font-medium text-ink">{r.site.name}</span>
                    <span class="ml-1.5 text-xs text-ink-3">{r.site.city}</span>
                  </td>
                  <td><ProductChip code={r.product.code} name={r.product.name} /></td>
                  <td class="r num">{r.gallons == null ? 'n/a' : int(r.gallons)}</td>
                  <td>
                    <div class="flex items-center gap-2">
                      <TankGauge gallons={r.gallons} capacity={r.capacity_gal} safety={r.safety_gal} product={r.product.code} openNow={r.reorder_window.open_now} showText={false} />
                      <span class="num w-9 text-right text-xs text-ink-2">{r.fill_pct}%</span>
                    </div>
                  </td>
                  <td><RunoutBadge severity={r.severity} minutes={r.minutes_to_runout} at={r.runout_at} /></td>
                  <td class="num text-xs {r.reorder_window.open_now ? 'font-semibold text-warn-ink' : 'text-ink-2'}">{windowText(r)}</td>
                  <td><Sparkline history={r.sparkline.history} forecast={r.sparkline.forecast} label={sparkLabel(r)} color="var(--u-prod-{r.product.code})" /></td>
                </tr>
              {/each}
            {/if}
          </tbody>
        </table>
      {/if}
    </div>
    <p class="text-xs text-ink-3">Keys: <span class="num">↑ ↓</span> rows · Enter opens site · 1 2 3 0 product · r reorder only</p>
  {/if}
</div>

<SiteDrawer siteId={open?.site ?? null} tankId={open?.tank ?? null} onclose={() => (open = null)} />
