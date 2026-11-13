<script lang="ts">
  import Plus from '@lucide/svelte/icons/plus';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import ChartColumnDecreasing from '@lucide/svelte/icons/chart-column-decreasing';
  import Upload from '@lucide/svelte/icons/upload';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Receipt from '@lucide/svelte/icons/receipt-text';
  import Button from '../lib/components/Button.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Num from '../lib/components/Num.svelte';
  import Swatch from '../lib/components/Swatch.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import Donut from '../lib/charts/Donut.svelte';
  import OwnershipBar from '../lib/charts/OwnershipBar.svelte';
  import type { Segment } from '../lib/charts/series';
  import { resource } from '../lib/stores/resource.svelte';
  import { getCap, getClasses, getSafes, getStakeholders, keys } from '../lib/data';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import { session, seriesKey } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts } from '../lib/stores/ui.svelte';
  import { shortcuts } from '../lib/stores/shortcuts.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { GROUP_LABEL, paletteIndex } from '../lib/model';
  import { txMeta } from '../lib/txtypes';
  import { fmtDate, fmtMoney, fmtPct, fmtPrice, fmtShares, fmtSharesSigned, lrPercents, todayISO, fmtMoneyCompact } from '../lib/format';
  import { Rational } from '../lib/engine/rational';

  const cid = $derived(router.route.params.cid as string);
  const asOfParam = $derived(router.query.get('asOf'));
  const asOf = $derived(asOfParam ?? todayISO());
  const basis = $derived<'fd' | 'os'>(router.query.get('basis') === 'os' ? 'os' : 'fd');

  $effect(() => page.set({ crumbs: [{ label: session.company?.name ?? '' }, { label: 'Overview' }], title: 'Overview' }));
  $effect(() =>
    shortcuts.register({
      n: () => router.navigate(cpath(cid, '/ledger/new')),
      f: () => router.setQuery({ basis: basis === 'fd' ? 'os' : null }),
    }),
  );

  const cap = resource(() => keys.cap(cid, asOf), () => getCap(cid, asOfParam), { keepPrevious: true });
  const safes = resource(() => keys.safes(cid, 'outstanding'), () => getSafes(cid, 'outstanding'));
  const classes = resource(() => keys.classes(cid), () => getClasses(cid));
  const people = resource(() => keys.stakeholders(cid), () => getStakeholders(cid));
  const recent = resource(
    () => `tx:${cid}:recent`,
    async () => (await unwrap(api.GET('/companies/{companyId}/transactions', { params: { path: { companyId: cid }, query: { limit: 5 } } }))).items,
  );

  const c = $derived(cap.data);
  const empty = $derived(!!c && c.timeline.events.length === 0 && c.stakeholders.length === 0);
  const palette = $derived(session.palette);

  let view = $state<'class' | 'type' | 'top'>('class');
  let activeSeg = $state<string | null>(null);

  const legend = $derived.by((): { key: string; label: string; shares: number; ratio: string; color: Segment['color'] }[] => {
    if (!c) return [];
    const sh = (o: { fdShares: number; osShares: number }) => (basis === 'fd' ? o.fdShares : o.osShares);
    const pc = (o: { fdPct: string; osPct: string }) => (basis === 'fd' ? o.fdPct : o.osPct);
    if (view === 'class') {
      const fd = c.totals.fullyDilutedShares;
      const rows: { key: string; label: string; shares: number; ratio: string; color: Segment['color'] }[] = [];
      let i = 0;
      for (const k of c.classes) {
        if (k.kind !== 'option_pool') rows.push({ key: k.shareClassId, label: k.name, shares: basis === 'fd' ? k.fdShares : k.asConvertedShares, ratio: pc(k), color: i++ as Segment['color'] });
        else if (basis === 'fd') {
          rows.push({ key: `${k.shareClassId}:out`, label: 'Options outstanding', shares: k.optionsOutstanding, ratio: Rational.of(BigInt(k.optionsOutstanding), BigInt(Math.max(1, fd))).toFixed(10), color: i++ as Segment['color'] });
          rows.push({ key: `${k.shareClassId}:avail`, label: 'Pool available', shares: k.poolAvailable, ratio: Rational.of(BigInt(k.poolAvailable), BigInt(Math.max(1, fd))).toFixed(10), color: 'pool' });
        }
      }
      return rows.filter((r) => r.shares > 0);
    }
    if (view === 'type') {
      return c.groups
        .filter((g) => basis === 'fd' || g.group !== 'pool_available')
        .map((g, i) => ({ key: g.group, label: GROUP_LABEL[g.group] ?? g.group, shares: sh(g), ratio: pc(g), color: g.group === 'pool_available' ? ('pool' as const) : (i as Segment['color']) }))
        .filter((r) => r.shares > 0);
    }
    const sorted = [...c.stakeholders].filter((s) => sh(s) > 0).sort((a, b) => sh(b) - sh(a));
    const top = sorted.slice(0, 7).map((s) => ({ key: s.stakeholderId, label: s.name, shares: sh(s), ratio: pc(s), color: paletteIndex(palette, seriesKey(s.group, s.stakeholderId)) as Segment['color'] }));
    const rest = sorted.slice(7);
    const out = [...top];
    if (rest.length) {
      const shares = rest.reduce((a, s) => a + sh(s), 0);
      out.push({ key: 'other', label: `Other (${rest.length})`, shares, ratio: Rational.sum(rest.map((s) => pc(s))).toFixed(10), color: null });
    }
    if (basis === 'fd' && c.totals.poolAvailable > 0) {
      const pool = c.groups.find((g) => g.group === 'pool_available');
      out.push({ key: 'pool', label: 'Option pool (available)', shares: c.totals.poolAvailable, ratio: pool?.fdPct ?? '0', color: 'pool' });
    }
    return out;
  });
  const legendPct = $derived(lrPercents(legend.map((l) => l.ratio)));
  const segments = $derived<Segment[]>(legend.map((l, i) => ({ key: l.key, label: l.label, frac: Rational.from(l.ratio).toNumber(), color: l.color, valueText: legendPct[i] ?? '' })));
  const total = $derived(c ? (basis === 'fd' ? c.totals.fullyDilutedShares : c.totals.outstandingShares) : 0);

  // Top holders (by stakeholder) for the single bar + table.
  const holders = $derived.by(() => {
    if (!c) return [];
    const sh = (o: { fdShares: number; osShares: number }) => (basis === 'fd' ? o.fdShares : o.osShares);
    return [...c.stakeholders].filter((s) => sh(s) > 0).sort((a, b) => sh(b) - sh(a));
  });
  const topRows = $derived(holders.slice(0, 8));
  const othersRows = $derived(holders.slice(8));
  const holderPct = $derived(lrPercents([...topRows.map((s) => (basis === 'fd' ? s.fdPct : s.osPct)), Rational.sum(othersRows.map((s) => (basis === 'fd' ? s.fdPct : s.osPct)))]));
  const barSegs = $derived<Segment[]>(
    c
      ? [
          ...topRows.map((s, i) => ({ key: s.stakeholderId, label: s.name, frac: Rational.from(basis === 'fd' ? s.fdPct : s.osPct).toNumber(), color: paletteIndex(palette, seriesKey(s.group, s.stakeholderId)) as Segment['color'], valueText: holderPct[i] ?? '' })),
          ...(othersRows.length ? [{ key: 'others', label: `Others (${othersRows.length})`, frac: Rational.from(holderPct.length ? Rational.sum(othersRows.map((s) => (basis === 'fd' ? s.fdPct : s.osPct))) : 0).toNumber(), color: null, valueText: holderPct[topRows.length] ?? '' }] : []),
          ...(basis === 'fd' && c.totals.poolAvailable > 0 ? [{ key: 'pool', label: 'Option pool', frac: Rational.from(c.groups.find((g) => g.group === 'pool_available')?.fdPct ?? '0').toNumber(), color: 'pool' as const, valueText: fmtPct(c.groups.find((g) => g.group === 'pool_available')?.fdPct) }] : []),
        ]
      : [],
  );

  const pool = $derived(c?.pools[0]);
  const nameOf = (id: string | undefined | null) => (id ? (people.data?.find((p) => p.id === id)?.name ?? c?.stakeholders.find((s) => s.stakeholderId === id)?.name ?? '—') : '—');
  const classOf = (id: string | undefined | null) => (id ? (classes.data?.find((k) => k.id === id)?.name ?? '—') : '');

  let creating = $state(false);
  async function modelConversion() {
    creating = true;
    try {
      const s = await unwrap(api.POST('/companies/{companyId}/scenarios', { params: { path: { companyId: cid } }, body: {} }));
      await router.navigate(cpath(cid, `/rounds/${s.id}`));
    } catch (e) {
      toasts.error(e instanceof ApiError ? (e.problem?.detail ?? 'Couldn’t create a scenario.') : 'Couldn’t create a scenario.');
    } finally {
      creating = false;
    }
  }
  function txSummary(t: NonNullable<typeof recent.data>[number]): string {
    const i = t.input as Record<string, unknown>;
    const who = nameOf((i.stakeholderId ?? i.fromStakeholderId) as string | undefined);
    if (t.type === 'transfer') return `${who} → ${nameOf(i.toStakeholderId as string)}`;
    if (t.type === 'authorize_pool') return classOf(i.poolClassId as string) || 'Option pool';
    if (t.type === 'exercise' || t.type === 'convert') return classOf((i.shareClassId as string) ?? '') || txMeta(t.type).label;
    return who;
  }
  const kpiId = (k: string) => `captable:${asOf}:total:${k}`;
</script>

<div class="mx-auto max-w-[1360px] space-y-3 px-6 py-5">
  <PageHeader title={session.company?.name ?? 'Overview'} overline="Company overview">
    {#snippet sub()}
      As of <span class="num text-text">{fmtDate(asOf)}</span>{#if asOfParam}
        · <a class="text-accent hover:underline" href={cpath(cid)}>Back to today</a>{/if}
    {/snippet}
    {#snippet actions()}
      <Segmented label="Basis" value={basis} options={[{ value: 'fd', label: 'Fully diluted' }, { value: 'os', label: 'Outstanding' }]} onchange={(v) => router.setQuery({ basis: v === 'os' ? 'os' : null })} />
      <Button icon={ChartColumnDecreasing} href={cpath(cid, '/exit')}>Model exit</Button>
      <Button icon={SlidersHorizontal} onclick={modelConversion} loading={creating}>New round scenario</Button>
      <Button variant="primary" icon={Plus} href={cpath(cid, '/ledger/new')} kbd="N">Add transaction</Button>
    {/snippet}
  </PageHeader>

  {#if cap.error}
    <ErrorCard what="the overview" error={cap.error} onretry={cap.reload} />
  {:else}
    <!-- KPIs -->
    <div class="panel grid grid-cols-2 lg:grid-cols-4" aria-busy={cap.loading}>
      {#each [{ k: 'fd', title: 'Fully diluted shares' }, { k: 'os', title: 'Outstanding shares' }, { k: 'pps', title: 'Last price per share' }, { k: 'pool', title: 'Option pool available' }] as tile, i (tile.k)}
        <section aria-labelledby="kpi-{tile.k}" class="border-border px-4 py-3 {i < 3 ? 'lg:border-r' : ''} {i % 2 === 0 ? 'border-r lg:border-r' : ''} {i < 2 ? 'border-b lg:border-b-0' : ''}">
          <h2 id="kpi-{tile.k}" class="caps-label">{tile.title}</h2>
          {#if !c}
            <Skeleton w="60%" h="22px" class="mt-1.5" /><Skeleton w="45%" h="11px" class="mt-1.5" />
          {:else if empty}
            <p class="kpi-value dash mt-0.5">—</p>
          {:else if tile.k === 'fd'}
            <p class="kpi-value mt-0.5"><Num value={fmtShares(c.totals.fullyDilutedShares)} id={kpiId('fdShares')} context="fully diluted shares" /></p>
            <p class="text-xs text-text-muted">Excludes SAFEs (<span class="num">{fmtShares(c.totals.safeEstimateShares)}</span> est.)</p>
          {:else if tile.k === 'os'}
            <p class="kpi-value mt-0.5"><Num value={fmtShares(c.totals.outstandingShares)} id={kpiId('osShares')} context="outstanding shares" /></p>
            <p class="text-xs text-text-muted">Issued, preferred as-converted</p>
          {:else if tile.k === 'pps'}
            {#if c.lastPricedRound}
              <p class="kpi-value mt-0.5"><Num value={fmtPrice(c.lastPricedRound.pricePerShare)} id="captable:{asOf}:lastPricePerShare" context="last price per share" /></p>
              <p class="truncate text-xs text-text-muted">{c.lastPricedRound.className}, {fmtDate(c.lastPricedRound.effectiveDate)}</p>
            {:else}
              <p class="kpi-value dash mt-0.5">—</p>
              <p class="text-xs text-text-muted">No priced round yet</p>
            {/if}
          {:else}
            <p class="kpi-value mt-0.5"><Num value={fmtShares(c.totals.poolAvailable)} id={kpiId('poolAvailable')} context="option pool available" /></p>
            <p class="text-xs text-text-muted">of <span class="num">{fmtShares(pool?.reserved ?? 0)}</span> reserved{pool ? ` · ${fmtShares(pool.granted)} granted` : ''}</p>
          {/if}
        </section>
      {/each}
    </div>

    {#if empty}
      <div class="panel">
        <EmptyState icon={Receipt} title="No shares on the books yet" body="Record founder share issuances, grants and SAFEs in the ledger, or import a CSV from your spreadsheet.">
          {#snippet actions()}
            {#if classes.data && classes.data.length === 0}
              <Button variant="primary" icon={Plus} href={cpath(cid, '/classes/new')}>Create a share class</Button>
            {:else}
              <Button variant="primary" icon={Plus} href={cpath(cid, '/ledger/new?type=issue_shares')}>Issue founder shares</Button>
            {/if}
            <Button icon={Upload} href={cpath(cid, '/ledger/import')}>Import CSV</Button>
          {/snippet}
        </EmptyState>
      </div>
    {:else}
      <div class="grid gap-3 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.35fr)]">
        <!-- Ownership donut -->
        <section class="panel p-4" aria-labelledby="own-h">
          <header class="flex flex-wrap items-center gap-3">
            <h2 id="own-h" class="text-sm font-semibold">Ownership, {basis === 'fd' ? 'fully diluted' : 'outstanding'}</h2>
            <Segmented compact label="Group ownership by" bind:value={view} class="ml-auto" options={[{ value: 'class', label: 'By class' }, { value: 'type', label: 'By holder type' }, { value: 'top', label: 'Top holders' }]} />
          </header>
          <div class="mt-4 flex flex-wrap items-start gap-6">
            {#if c}
              <Donut segments={segments} bind:active={activeSeg} centerValue={fmtShares(total)} centerLabel={basis === 'fd' ? 'fully diluted' : 'outstanding'} label="Ownership {view === 'class' ? 'by class' : view === 'type' ? 'by holder type' : 'by top holders'}" />
              <table class="tbl dense min-w-[16rem] flex-1">
                <caption class="vh">Ownership legend</caption>
                <thead><tr><th scope="col">{view === 'class' ? 'Class' : view === 'type' ? 'Holder type' : 'Holder'}</th><th scope="col" class="r">Shares</th><th scope="col" class="r">%</th></tr></thead>
                <tbody>
                  {#each legend as l, i (l.key)}
                    <tr onmouseenter={() => (activeSeg = l.key)} onmouseleave={() => (activeSeg = null)} onfocusin={() => (activeSeg = l.key)} aria-selected={activeSeg === l.key}>
                      <td><span class="flex items-center gap-2"><Swatch index={l.color} />{l.label}</span></td>
                      <td class="r">{fmtShares(l.shares)}</td>
                      <td class="r">{legendPct[i]}</td>
                    </tr>
                  {/each}
                </tbody>
                <tfoot><tr><td>Total</td><td class="r">{fmtShares(total)}</td><td class="r">100.00%</td></tr></tfoot>
              </table>
            {:else}
              <span class="skel block size-[180px] rounded-full"></span>
              <div class="flex-1 space-y-2">{#each [0, 1, 2, 3] as i (i)}<Skeleton h="14px" />{/each}</div>
            {/if}
          </div>
        </section>

        <!-- Top holders -->
        <section class="panel overflow-hidden" aria-labelledby="top-h">
          <header class="flex items-center gap-3 px-4 pt-3.5 pb-3">
            <h2 id="top-h" class="text-sm font-semibold">Top holders</h2>
            <a href={cpath(cid, '/captable')} class="ml-auto inline-flex items-center gap-1 text-xs font-semibold text-accent hover:underline">View cap table <ArrowRight size={12} strokeWidth={1.8} aria-hidden="true" /></a>
          </header>
          <div class="px-4 pb-3">{#if c}<OwnershipBar segments={barSegs} label="Top holders, {basis === 'fd' ? 'fully diluted' : 'outstanding'}" />{:else}<Skeleton h="28px" />{/if}</div>
          <table class="tbl">
            <caption class="vh">Top holders</caption>
            <thead><tr><th scope="col">Stakeholder</th><th scope="col" class="r">{basis === 'fd' ? 'FD shares' : 'Shares'}</th><th scope="col" class="r">{basis === 'fd' ? 'FD %' : 'OS %'}</th></tr></thead>
            <tbody>
              {#if !c}
                {#each [0, 1, 2, 3, 4, 5] as i (i)}<tr><td><Skeleton w="50%" /></td><td><Skeleton w="60%" class="ml-auto" /></td><td><Skeleton w="50%" class="ml-auto" /></td></tr>{/each}
              {:else}
                {#each topRows as s, i (s.stakeholderId)}
                  <tr>
                    <td><a href={cpath(cid, `/stakeholders/${s.stakeholderId}`)} class="flex items-center gap-2.5 no-underline hover:underline"><Swatch index={paletteIndex(palette, seriesKey(s.group, s.stakeholderId))} /><span class="font-semibold">{s.name}</span><span class="text-xs text-text-muted capitalize">{s.kind}</span></a></td>
                    <td class="r"><Num value={fmtShares(basis === 'fd' ? s.fdShares : s.osShares)} id="captable:{asOf}:holder:{s.stakeholderId}:{basis === 'fd' ? 'fdShares' : 'osShares'}" context="{s.name} shares" /></td>
                    <td class="r"><Num value={holderPct[i] ?? ''} id="captable:{asOf}:holder:{s.stakeholderId}:{basis === 'fd' ? 'fdPct' : 'osPct'}" context="{s.name} ownership" /></td>
                  </tr>
                {/each}
                {#if othersRows.length}
                  <tr><td><span class="flex items-center gap-2.5"><Swatch index={null} /><span class="text-text-muted">Others ({othersRows.length})</span></span></td><td class="r">{fmtShares(othersRows.reduce((a, s) => a + (basis === 'fd' ? s.fdShares : s.osShares), 0))}</td><td class="r">{holderPct[topRows.length]}</td></tr>
                {/if}
                {#if basis === 'fd' && c.totals.poolAvailable > 0}
                  <tr class="last-row"><td><span class="flex items-center gap-2.5"><Swatch index="pool" /><span class="font-semibold">Option pool</span><span class="text-xs text-text-muted">unallocated</span></span></td><td class="r">{fmtShares(c.totals.poolAvailable)}</td><td class="r">{fmtPct(c.groups.find((g) => g.group === 'pool_available')?.fdPct)}</td></tr>
                {/if}
              {/if}
            </tbody>
          </table>
        </section>
      </div>

      <div class="grid gap-3 xl:grid-cols-2">
        <!-- Convertibles -->
        <section class="panel p-4" aria-labelledby="safe-h">
          <header class="flex items-center gap-3">
            <h2 id="safe-h" class="text-sm font-semibold">Outstanding convertibles</h2>
            {#if safes.data?.length}<span class="tag">{safes.data.length} SAFE{safes.data.length === 1 ? '' : 's'} · {fmtMoneyCompact(c?.totals.safePrincipal)}</span>{/if}
          </header>
          {#if safes.loading}
            <div class="mt-3 space-y-2"><Skeleton h="14px" /><Skeleton h="14px" w="70%" /></div>
          {:else if safes.error}
            <p class="mt-3 text-sm text-text-muted">Couldn’t load SAFEs. <button class="font-semibold text-accent" onclick={safes.reload}>Retry</button></p>
          {:else if !safes.data?.length}
            <p class="mt-3 text-sm text-text-muted">No outstanding SAFEs. Converted SAFEs appear in the ledger.</p>
          {:else}
            <ul class="mt-2 divide-y divide-border">
              {#each safes.data as s (s.id)}
                <li class="flex flex-wrap items-baseline gap-x-3 gap-y-1 py-2.5 text-sm">
                  <a class="font-semibold no-underline hover:underline" href={cpath(cid, `/stakeholders/${s.stakeholder.id}`)}>{s.stakeholder.name}</a>
                  <span class="num">{fmtMoney(s.principal)}</span>
                  <span class="text-xs text-text-muted">post-money SAFE · cap <span class="num text-text">{fmtMoney(s.valuationCap)}</span>{s.discount ? ` · ${fmtPct(s.discount, 0)} discount` : ''}</span>
                  {#if s.estimate}<span class="ml-auto text-xs text-text-muted">est. <Num value={fmtShares(s.estimate.shares)} id="safe:{s.id}:{asOf}:estimate" context="{s.stakeholder.name} SAFE as-converted estimate" /> sh · {fmtPct(s.estimate.ownership)}</span>{/if}
                </li>
              {/each}
            </ul>
            <Button variant="link" class="mt-2 text-sm" onclick={modelConversion}>Model conversion in a round →</Button>
          {/if}
        </section>

        <!-- Recent activity -->
        <section class="panel p-4" aria-labelledby="act-h">
          <header class="flex items-center gap-3">
            <h2 id="act-h" class="text-sm font-semibold">Recent activity</h2>
            <a href={cpath(cid, '/ledger')} class="ml-auto inline-flex items-center gap-1 text-xs font-semibold text-accent hover:underline">View ledger <ArrowRight size={12} strokeWidth={1.8} aria-hidden="true" /></a>
          </header>
          {#if recent.loading}
            <div class="mt-3 space-y-2">{#each [0, 1, 2] as i (i)}<Skeleton h="14px" />{/each}</div>
          {:else if recent.error}
            <p class="mt-3 text-sm text-text-muted">Couldn’t load recent activity. <button class="font-semibold text-accent" onclick={recent.reload}>Retry</button></p>
          {:else if !recent.data?.length}
            <p class="mt-3 text-sm text-text-muted">Nothing recorded yet.</p>
          {:else}
            <ul class="mt-2 divide-y divide-border">
              {#each recent.data as t (t.id)}
                <li>
                  <a href={cpath(cid, `/ledger/${t.id}`)} class="-mx-2 flex items-center gap-3 rounded-sm px-2 py-2 text-sm no-underline hover:bg-surface-hover">
                    <span class="num w-9 text-xs text-text-muted">#{t.seq}</span>
                    <span class="num w-24 shrink-0 text-xs text-text-muted">{fmtDate(t.effectiveDate)}</span>
                    <span class="w-28 shrink-0 font-medium">{txMeta(t.type).label}</span>
                    <span class="min-w-0 flex-1 truncate text-text-muted">{txSummary(t)}</span>
                    <span class="num text-xs">{t.derived.quantityDelta ? fmtSharesSigned(t.derived.quantityDelta) : t.derived.amount ? fmtMoney(t.derived.amount) : ''}</span>
                  </a>
                </li>
              {/each}
            </ul>
          {/if}
        </section>
      </div>
      {#if c && c.totals.liquidationPreference !== '0.00'}
        <p class="text-xs text-text-muted">Total liquidation preference <span class="num text-text">{fmtMoney(c.totals.liquidationPreference)}</span> across preferred classes{c.lastPricedRound ? ` · last round priced at ${fmtPrice(c.lastPricedRound.pricePerShare)}` : ''} · engine <span class="num">{c.engineVersion}</span>.</p>
      {/if}
    {/if}
  {/if}
</div>
