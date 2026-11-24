<script lang="ts">
  import { onMount } from 'svelte';
  import { api, reason, unwrap } from '../lib/api/client';
  import type { BestBuyResponse, BuyOption, PriceHistory } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { lookups } from '../lib/stores/lookups.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { router } from '../lib/router.svelte';
  import { cents, dateLabel, gal, int, km, micros4, perGal } from '../lib/format';
  import { rowNav, isTyping } from '../lib/components/rowNav';
  import Segmented from '../lib/components/Segmented.svelte';
  import Select from '../lib/components/Select.svelte';
  import Field from '../lib/components/Field.svelte';
  import Button from '../lib/components/Button.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorPanel from '../lib/components/ErrorPanel.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import Sparkline from '../lib/components/Sparkline.svelte';
  import Equation from '../lib/components/Equation.svelte';

  let productId = $state(router.query.get('product') ?? '');
  let siteId = $state(router.query.get('site') ?? '');
  let volume = $state(router.query.get('gallons') ?? '9000');
  let volDebounced = $state(router.query.get('gallons') ?? '9000');
  let refError = $state<string | null>(null);
  let why = $state<BuyOption | null>(null);
  let focused = $state(0);
  let creating = $state(false);

  const vol = $derived(Number.parseInt(volDebounced.replace(/[, ]/g, ''), 10));
  const volError = $derived(Number.isFinite(vol) && vol >= 1 && vol <= 20000 ? null : 'Enter a volume from 1 to 20,000 gal.');
  const ready = $derived(productId !== '' && siteId !== '' && !volError);

  const res = new Resource<BestBuyResponse>(() =>
    unwrap(api.GET('/api/best-buy', { params: { query: { product_id: Number(productId), site_id: Number(siteId), gallons: vol } } })),
  );
  const hist = new Resource<PriceHistory>(() => unwrap(api.GET('/api/rack-prices/history', { params: { query: { product_id: Number(productId), days: 7 } } })));

  async function loadRefs() {
    refError = null;
    try {
      await Promise.all([lookups.loadProducts(), lookups.loadSites(), lookups.loadTerminals()]);
      if (!productId && lookups.products[0]) productId = String(lookups.products[0].id);
    } catch (e) {
      refError = reason(e);
    }
  }
  onMount(() => void loadRefs());

  $effect(() => {
    const t = setTimeout(() => (volDebounced = volume), 250);
    return () => clearTimeout(t);
  });
  $effect(() => {
    void [productId, siteId, vol, session.epoch];
    router.setQuery({ product: productId || null, site: siteId || null, gallons: vol && vol !== 9000 ? String(vol) : null });
    if (ready) {
      focused = 0;
      void res.load();
    }
  });
  $effect(() => {
    void [productId, session.epoch];
    if (productId) void hist.load();
  });

  const productCode = $derived(lookups.products.find((p) => String(p.id) === productId)?.code ?? 'regular');
  const siteOptions = $derived([{ value: '', label: 'Choose a site' }, ...lookups.sites.map((s) => ({ value: String(s.id), label: `${s.name} · ${s.city}` }))]);
  const options = $derived(res.data?.options ?? []);
  const anyRankable = $derived(options.some((o) => o.rankable));
  const best = $derived(options.find((o) => o.rank === 1) ?? null);

  async function createFrom(o: BuyOption) {
    if (!o.rankable) {
      toasts.warn(`${o.terminal.name} has no allocation left for this product.`);
      return;
    }
    creating = true;
    try {
      const l = await unwrap(
        api.POST('/api/loads', {
          body: { product_id: Number(productId), terminal_id: o.terminal.id, supplier_id: o.supplier.id, drops: [{ site_id: Number(siteId) }] },
        }),
      );
      toasts.success(`${l.code} created from ${o.terminal.name}. Place it on the Dispatch Board.`, { label: 'Open Dispatch', run: () => router.go('/dispatch') });
    } catch (e) {
      toasts.error(`Couldn't create the load. ${reason(e)}`);
    } finally {
      creating = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (isTyping(e) || e.metaKey || e.ctrlKey || e.altKey || document.querySelector('[aria-modal="true"]')) return;
    const ps = lookups.products;
    const i = ps.findIndex((p) => String(p.id) === productId);
    if (e.key === ']' && ps.length) productId = String(ps[(i + 1) % ps.length]!.id);
    else if (e.key === '[' && ps.length) productId = String(ps[(i - 1 + ps.length) % ps.length]!.id);
    else if (e.key === 'c' && options[focused]) void createFrom(options[focused]!);
  }

  const terminalsWithSeries = $derived(
    (hist.data?.series ?? []).map((s) => ({
      s,
      name: lookups.terminalName(s.terminal_id),
      supplier: lookups.supplierName(s.supplier_id),
    })),
  );
</script>

<svelte:window {onkeydown} />

<div class="flex flex-col gap-3 p-4">
  <h1 class="text-lg font-[650]">Best Buy</h1>
  {#if refError}
    <ErrorPanel message="Couldn't rank buying options. {refError}" onretry={loadRefs} />
  {/if}
  <div class="grid grid-cols-[300px_1fr] items-start gap-3">
    <aside class="u-card flex flex-col gap-4 p-4" aria-label="Buying options">
      <div class="flex flex-col gap-1">
        <span class="text-xs text-ink-2" id="bb-product">Product</span>
        {#if lookups.products.length}
          <Segmented
            label="Product"
            bind:value={productId}
            options={lookups.products.map((p) => ({ value: String(p.id), label: p.name, swatch: p.code }))}
          />
        {:else}
          <span class="u-skel w-full"></span>
        {/if}
      </div>
      <Select label="Destination site" bind:value={siteId} options={siteOptions} />
      <Field label="Volume" unit="gal" numeric inputmode="numeric" bind:value={volume} error={volError} helper="Default 9,000 gal (one full load)." />
      <p class="text-xs text-ink-3"><span class="num">[ ]</span> product · Enter why · c create load</p>
    </aside>

    <section class="flex min-w-0 flex-col gap-3" aria-label="Ranking">
      <div class="u-card overflow-hidden">
        {#if !ready}
          <EmptyState message="Choose a product and a site to rank terminals." />
        {:else if res.error}
          <div class="p-4"><ErrorPanel message="Couldn't rank buying options. {res.error}" onretry={() => res.load()} /></div>
        {:else if res.data && !res.loading && !anyRankable}
          <EmptyState message="No terminal can supply this product with allocation left. Review contracts in Setup.">
            {#snippet action()}<Button onclick={() => router.go('/setup?tab=terminals')}>Open Setup</Button>{/snippet}
          </EmptyState>
        {:else}
          <table class="u-table" aria-label="Terminal options ranked by landed cost" aria-busy={res.loading}>
            <thead>
              <tr>
                <th scope="col" class="w-14">Rank</th>
                <th scope="col">Terminal</th>
                <th scope="col">Supplier</th>
                <th scope="col" class="r">Rack</th>
                <th scope="col" class="r">Freight</th>
                <th scope="col" class="r">Tax</th>
                <th scope="col" class="r">Landed $/gal</th>
                <th scope="col" class="r">Load total</th>
                <th scope="col">Allocation left</th>
                <th scope="col"><span class="sr-only">Why</span></th>
              </tr>
            </thead>
            <tbody use:rowNav={{ onEnter: (i) => (why = options[i] ?? null), onFocus: (i) => (focused = i) }}>
              {#if res.loading && !res.data}
                <SkeletonRows rows={5} cols={10} />
              {:else}
                {#each options as o, i (o.contract_id + '-' + o.rack_price_id)}
                  <tr
                    data-row
                    tabindex="-1"
                    aria-selected={focused === i}
                    class="{o.rank === 1 ? 'bg-ok-soft' : ''} {o.rankable ? '' : 'text-ink-3'}"
                    onclick={() => (focused = i)}
                    ondblclick={() => (why = o)}
                  >
                    <td class="num">
                      {#if o.rank === 1}
                        <span class="u-pill u-sev-green"><i aria-hidden="true"></i>1<span class="sr-only">, Best buy</span></span>
                      {:else}{o.rank ?? 'n/a'}{/if}
                    </td>
                    <td>
                      <div class="font-medium {o.rankable ? 'text-ink' : ''}">{o.terminal.name}</div>
                      <div class="text-xs {o.rank === 1 ? 'text-ink-2' : 'text-ink-3'}">{o.terminal.city}</div>
                    </td>
                    <td>{o.supplier.name}{#if o.rank === 1}<span class="ml-2 text-2xs font-semibold uppercase tracking-wider text-ok-ink">Best buy</span>{/if}</td>
                    <td class="r num">{micros4(o.rack_micros)}</td>
                    <td class="r num">{micros4(o.freight_micros)}</td>
                    <td class="r num">{micros4(o.tax_micros)}</td>
                    <td class="r num font-bold {o.rankable ? 'text-ink' : ''}">{perGal(o.landed_micros)}</td>
                    <td class="r num">{cents(o.total_cents)}</td>
                    <td>
                      {#if o.rankable}
                        <div class="flex items-center gap-2">
                          <div class="h-1.5 w-16 rounded-full bg-surface-3" aria-hidden="true">
                            <div class="h-full rounded-full bg-accent" style="width: {Math.max(0, Math.min(100, (o.allocation_remaining_gal / Math.max(o.allocation_gal, 1)) * 100))}%"></div>
                          </div>
                          <span class="num text-xs">{int(o.allocation_remaining_gal)}</span>
                        </div>
                      {:else}
                        <span class="text-xs">{o.excluded_reason === 'no_price_today' ? 'No price today' : 'Allocation exhausted'}</span>
                      {/if}
                    </td>
                    <td><Button size="sm" variant="ghost" onclick={() => (why = o)} aria-label="Why {o.terminal.name} {o.supplier.name}">Why</Button></td>
                  </tr>
                {/each}
              {/if}
            </tbody>
          </table>
        {/if}
      </div>
      {#if ready && best}
        <div class="flex items-center gap-3 text-sm text-ink-2">
          <span>Best for <span class="num text-ink">{gal(res.data?.gallons)}</span>: <b class="text-ink">{best.terminal.name}</b> via {best.supplier.name} at <b class="num text-ink">{perGal(best.landed_micros)}</b></span>
          <Button size="sm" variant="primary" loading={creating} onclick={() => createFrom(options[focused] ?? best)}>Create load from this option</Button>
        </div>
      {/if}

      <section class="u-card p-4" aria-labelledby="ph-h">
        <h2 id="ph-h" class="mb-3 text-sm font-semibold">Rack price, last 7 days <span class="font-normal text-ink-3">· {lookups.products.find((p) => String(p.id) === productId)?.name ?? ''}</span></h2>
        {#if hist.error}
          <ErrorPanel compact message="Couldn't load price history. {hist.error}" onretry={() => hist.load()} />
        {:else if hist.loading && !hist.data}
          <div class="grid grid-cols-5 gap-3" aria-busy="true">{#each [0, 1, 2, 3, 4] as i (i)}<div class="u-skel h-16! w-full"></div>{/each}</div>
        {:else if terminalsWithSeries.length === 0}
          <p class="text-xs text-ink-3">No rack prices recorded for this product in the last 7 days.</p>
        {:else}
          <ul class="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-3">
            {#each terminalsWithSeries as { s, name, supplier } (s.terminal_id + '-' + s.supplier_id)}
              {@const pts = s.points.map((p) => p.price_micros)}
              {@const last = s.points[s.points.length - 1]}
              <li class="rounded-sm border border-line p-3">
                <div class="truncate text-xs font-medium">{name}</div>
                <div class="truncate text-2xs text-ink-3">{supplier}</div>
                <div class="my-2">
                  <Sparkline
                    history={pts}
                    width={156}
                    height={32}
                    highlightLast
                    color="var(--u-prod-{productCode})"
                    label="{name} rack price {s.points[0] ? dateLabel(s.points[0].date) : ''} to {last ? dateLabel(last.date) : ''}: {micros4(pts[0])} to {micros4(pts[pts.length - 1])} dollars per gallon"
                  />
                </div>
                <div class="flex justify-between text-2xs"><span class="text-ink-3">today</span><span class="num font-semibold">{last ? perGal(last.price_micros) : 'n/a'}</span></div>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    </section>
  </div>
</div>

<Drawer open={why != null} title="Why {why?.terminal.name ?? ''}" onclose={() => (why = null)}>
  {#snippet subtitle()}{#if why}<span class="text-xs text-ink-3">{why.supplier.name} · contract {why.contract_id}</span>{/if}{/snippet}
  {#if why}
    {@const w = why.why}
    <h3 class="u-section-h mt-0">Landed cost</h3>
    <p class="num mb-2 rounded-sm bg-surface-2 px-3 py-2 text-xs">
      {micros4(why.rack_micros)} rack + {micros4(why.freight_micros)} freight ({km(w.road_m)}) + {micros4(why.tax_micros)} tax = <b>{micros4(why.landed_micros)}</b>
    </p>
    <Equation
      label="Landed cost arithmetic"
      rows={[
        ['Rack', perGal(why.rack_micros)],
        ['Freight', perGal(why.freight_micros)],
        ['Tax (flat)', perGal(why.tax_micros)],
        ['Landed', perGal(why.landed_micros)],
        [`Total for ${gal(res.data?.gallons)}`, cents(why.total_cents)],
      ]}
    />
    <h3 class="u-section-h">Freight</h3>
    <Equation
      label="Freight arithmetic"
      rows={[
        ['Straight line', km(w.straight_m)],
        ['Road factor', `x ${(w.road_factor_milli / 1000).toFixed(2)}`],
        ['Road distance', km(w.road_m)],
        ['Carrier rate', `${micros4(w.freight_rate_micros_per_gal_km)} $/gal·km`],
        ['Freight', `${km(w.road_m)} x rate = ${micros4(why.freight_micros)}`],
      ]}
    />
    <h3 class="u-section-h">Allocation</h3>
    <Equation
      label="Allocation"
      rows={[
        ['Contract allocation', gal(why.allocation_gal)],
        ['Remaining', gal(why.allocation_remaining_gal)],
        ['Rankable', why.rankable ? 'yes' : why.excluded_reason === 'no_price_today' ? 'no, no price today' : 'no, allocation exhausted'],
      ]}
    />
  {/if}
  {#snippet footer()}
    <Button onclick={() => (why = null)}>Close</Button>
    {#if why?.rankable}<Button variant="primary" loading={creating} onclick={() => why && createFrom(why)}>Create load</Button>{/if}
  {/snippet}
</Drawer>
