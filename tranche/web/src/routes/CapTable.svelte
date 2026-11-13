<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import Rows3 from '@lucide/svelte/icons/rows-3';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Search from '@lucide/svelte/icons/search';
  import Plus from '@lucide/svelte/icons/plus';
  import Upload from '@lucide/svelte/icons/upload';
  import Table from '@lucide/svelte/icons/table';
  import Button from '../lib/components/Button.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Num from '../lib/components/Num.svelte';
  import Swatch from '../lib/components/Swatch.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import Banner from '../lib/components/Banner.svelte';
  import Checkbox from '../lib/components/Checkbox.svelte';
  import TimelineScrubber from '../lib/charts/TimelineScrubber.svelte';
  import OwnershipBar from '../lib/charts/OwnershipBar.svelte';
  import type { Segment } from '../lib/charts/series';
  import { resource } from '../lib/stores/resource.svelte';
  import { getCap, keys } from '../lib/data';
  import { session, seriesKey } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts, density, announcer } from '../lib/stores/ui.svelte';
  import { shortcuts } from '../lib/stores/shortcuts.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { downloadText, toCsv, type Schemas } from '../lib/api/client';
  import { GROUP_LABEL, KIND_LABEL, paletteIndex } from '../lib/model';
  import { grid } from '../lib/grid';
  import { fmtDate, fmtMoney, fmtPct, fmtPts, fmtShares, deltaTone, lrPercents, todayISO, slugify } from '../lib/format';
  import { Rational } from '../lib/engine/rational';

  type Row = Schemas['CapTableHolderRow'];

  const cid = $derived(router.route.params.cid as string);
  const today = todayISO();
  const view = $derived<'stakeholder' | 'class'>(router.query.get('view') === 'class' ? 'class' : 'stakeholder');
  const basis = $derived<'fd' | 'os'>(router.query.get('basis') === 'os' ? 'os' : 'fd');
  const urlAsOf = $derived(router.query.get('asOf') ?? today);
  let asOf = $state(router.query.get('asOf') ?? todayISO());
  let fetchAsOf = $state(router.query.get('asOf') ?? todayISO());
  let includeSafes = $state(false);
  let q = $state('');
  let collapsed = $state<Record<string, boolean>>({});

  $effect(() => {
    // URL → state (back/forward, palette "Set as-of date…")
    const u = urlAsOf;
    if (u !== asOf && !scrubbing) {
      asOf = u;
      fetchAsOf = u;
    }
  });

  $effect(() => page.set({ crumbs: [{ label: session.company?.name ?? '' }, { label: 'Cap table' }], title: 'Cap table' }));

  const cap = resource(() => keys.cap(cid, fetchAsOf), () => getCap(cid, fetchAsOf === today ? null : fetchAsOf), { keepPrevious: true });
  const c = $derived(cap.data);
  const palette = $derived(session.palette);

  // Previous scrub position for Δ chips.
  let prevCap = $state<Schemas['CapTable'] | null>(null);
  let lastShown: Schemas['CapTable'] | null = null;
  $effect(() => {
    const d = cap.data;
    if (d && d !== lastShown) {
      if (lastShown && lastShown.asOf !== d.asOf) prevCap = lastShown;
      lastShown = d;
    }
  });

  let scrubbing = false;
  let fetchTimer: ReturnType<typeof setTimeout> | null = null;
  let urlTimer: ReturnType<typeof setTimeout> | null = null;
  function scrubTo(d: string) {
    scrubbing = true;
    asOf = d;
    if (fetchTimer) clearTimeout(fetchTimer);
    fetchTimer = setTimeout(() => (fetchAsOf = d), 150);
    if (urlTimer) clearTimeout(urlTimer);
    urlTimer = setTimeout(() => {
      router.setQuery({ asOf: d === today ? null : d }, { replace: true });
      scrubbing = false;
    }, 300);
  }
  function settle(d: string) {
    setTimeout(() => {
      if (cap.data) announcer.say(`As of ${fmtDate(d)}: ${fmtShares(cap.data.totals.fullyDilutedShares)} fully diluted shares.`);
    }, 400);
  }
  function stepDate(dir: 1 | -1) {
    if (!c) return;
    const dates = [...new Set([c.timeline.firstTxDate ?? today, ...c.timeline.events.map((e) => e.date), today])].filter((d) => d <= today).sort();
    const next = dir > 0 ? (dates.find((d) => d > asOf) ?? today) : ([...dates].reverse().find((d) => d < asOf) ?? dates[0] ?? today);
    scrubTo(next);
    settle(next);
  }

  $effect(() =>
    shortcuts.register({
      f: () => router.setQuery({ basis: basis === 'fd' ? 'os' : null }),
      v: () => router.setQuery({ view: view === 'stakeholder' ? 'class' : null }),
      '[': () => stepDate(-1),
      ']': () => stepDate(1),
    }),
  );

  const preferred = $derived((c?.classes ?? []).filter((k) => k.kind === 'preferred').sort((a, b) => (a.seniority ?? 99) - (b.seniority ?? 99)));
  const commons = $derived((c?.classes ?? []).filter((k) => k.kind === 'common'));
  const holdingOf = (r: Row, classId: string) => r.holdings.find((h) => h.shareClassId === classId)?.asConvertedShares ?? 0;
  const sharesOf = (r: Row) => (basis === 'fd' ? r.fdShares : r.osShares);
  const pctOf = (r: { fdPct: string; osPct: string }) => (basis === 'fd' ? r.fdPct : r.osPct);

  const filtered = $derived.by(() => {
    if (!c) return [];
    const needle = q.trim().toLowerCase();
    return c.stakeholders.filter((r) => (basis === 'fd' ? r.fdShares > 0 : r.osShares > 0) || (includeSafes && r.safeEstimateShares > 0)).filter((r) => !needle || r.name.toLowerCase().includes(needle));
  });
  const groupsOrder = ['founders', 'employees_advisors', 'investors', 'other'] as const;
  const grouped = $derived(groupsOrder.map((g) => ({ g, rows: filtered.filter((r) => r.group === g) })).filter((x) => x.rows.length > 0));
  // Largest-remainder % over every displayed row (+ pool), so the column sums to 100.00%.
  const pctMap = $derived.by(() => {
    if (!c) return new Map<string, string>();
    const all = c.stakeholders.filter((r) => sharesOf(r) > 0);
    const pool = basis === 'fd' ? (c.groups.find((g) => g.group === 'pool_available')?.fdPct ?? '0') : '0';
    const out = lrPercents([...all.map((r) => pctOf(r)), pool]);
    const m = new Map(all.map((r, i) => [r.stakeholderId, out[i] ?? '']));
    m.set('pool', out[all.length] ?? '');
    return m;
  });
  const prevPct = (id: string): string | null => {
    const r = prevCap?.stakeholders.find((x) => x.stakeholderId === id);
    return r ? pctOf(r) : prevCap ? '0' : null;
  };
  const totalShares = $derived(c ? (basis === 'fd' ? c.totals.fullyDilutedShares : c.totals.outstandingShares) : 0);
  const notToday = $derived(asOf !== today);
  const beforeFirst = $derived(!!c?.timeline.firstTxDate && asOf < c.timeline.firstTxDate);
  const empty = $derived(!!c && !c.timeline.firstTxDate);

  const barSegs = $derived.by((): Segment[] => {
    if (!c) return [];
    const segs = new Map<string, Segment>();
    for (const r of c.stakeholders) {
      if (sharesOf(r) <= 0) continue;
      const k = seriesKey(r.group, r.stakeholderId);
      const idx = paletteIndex(palette, k);
      const key = idx === null ? 'other' : k;
      const prev = segs.get(key);
      const f = Rational.from(pctOf(r)).toNumber();
      if (prev) prev.frac += f;
      else segs.set(key, { key, label: idx === null ? 'Other' : r.group === 'employees_advisors' ? 'Employees & advisors' : r.name, frac: f, color: idx, valueText: '' });
    }
    if (basis === 'fd' && c.totals.poolAvailable > 0) segs.set('pool', { key: 'pool', label: 'Option pool (available)', frac: Rational.from(c.groups.find((g) => g.group === 'pool_available')?.fdPct ?? '0').toNumber(), color: 'pool', valueText: '' });
    const list = [...segs.values()];
    list.forEach((s) => (s.valueText = `${(s.frac * 100).toFixed(1)}%`));
    return list;
  });

  function exportCsv() {
    if (!c) return;
    const slug = session.company?.slug ?? slugify(session.company?.name ?? 'company');
    let rows: (string | number | null)[][];
    if (view === 'class') {
      rows = [['class', 'kind', 'authorized', 'issued', 'outstanding_as_converted', 'options_outstanding', 'pool_available', 'fd_shares', 'fd_pct', 'os_pct', 'liquidation_preference', 'seniority']];
      for (const k of c.classes) rows.push([k.name, k.kind, k.authorized, k.issued, k.asConvertedShares, k.optionsOutstanding, k.poolAvailable, k.fdShares, k.fdPct, k.osPct, k.liquidationPreference, k.seniority]);
    } else {
      rows = [['stakeholder', 'kind', 'group', ...commons.map((k) => k.name), ...preferred.map((k) => k.name), ...(basis === 'fd' ? ['options_vested', 'options_unvested'] : []), ...(includeSafes ? ['safe_estimate_shares'] : []), basis === 'fd' ? 'fd_shares' : 'os_shares', basis === 'fd' ? 'fd_pct' : 'os_pct']];
      for (const r of filtered) rows.push([r.name, r.kind, r.group, ...commons.map((k) => holdingOf(r, k.shareClassId)), ...preferred.map((k) => holdingOf(r, k.shareClassId)), ...(basis === 'fd' ? [r.options.vested, r.options.unvested] : []), ...(includeSafes ? [r.safeEstimateShares] : []), sharesOf(r), pctOf(r)]);
      if (basis === 'fd') rows.push(['Option pool (available)', '', 'pool_available', ...commons.map(() => 0), ...preferred.map(() => 0), 0, 0, ...(includeSafes ? [0] : []), c.totals.poolAvailable, c.groups.find((g) => g.group === 'pool_available')?.fdPct ?? '0']);
    }
    downloadText(`${slug}_captable_${basis}_${asOf}.csv`, toCsv(rows));
    toasts.success(`Exported cap table (${rows.length - 1} rows).`);
  }
  const hid = (id: string, f: string) => `captable:${asOf}:holder:${id}:${f}`;
</script>

<div class="mx-auto max-w-[1440px] space-y-3 px-6 py-5">
  <PageHeader title="Cap table" overline={basis === 'fd' ? 'Fully diluted' : 'Outstanding'}>
    {#snippet sub()}As of <span class="num text-text">{fmtDate(asOf)}</span> · {view === 'class' ? 'by share class' : 'by stakeholder'}{/snippet}
    {#snippet actions()}
      <Button icon={Download} onclick={exportCsv}>Export CSV</Button>
      <Button variant="primary" icon={Plus} href={cpath(cid, '/ledger/new')}>Add transaction</Button>
    {/snippet}
  </PageHeader>

  {#if cap.error && !c}
    <ErrorCard what="the cap table" error={cap.error} onretry={cap.reload} overviewHref={cpath(cid)} />
  {:else if empty}
    <div class="panel">
      <EmptyState icon={Table} title="No shares on the books yet" body="Record founder share issuances, grants and SAFEs in the ledger, or import a CSV from your spreadsheet.">
        {#snippet actions()}
          <Button variant="primary" icon={Plus} href={cpath(cid, '/ledger/new?type=issue_shares')}>Issue founder shares</Button>
          <Button icon={Upload} href={cpath(cid, '/ledger/import')}>Import CSV</Button>
        {/snippet}
      </EmptyState>
    </div>
  {:else}
    <section class="panel px-4 pt-3 pb-2" aria-label="Cap table view">
      <div role="toolbar" aria-label="Cap table view" class="flex flex-wrap items-center gap-2">
        <Segmented label="View" value={view} options={[{ value: 'stakeholder', label: 'By stakeholder', hint: 'V' }, { value: 'class', label: 'By class', hint: 'V' }]} onchange={(v) => router.setQuery({ view: v === 'class' ? 'class' : null })} />
        <Segmented label="Basis" value={basis} options={[{ value: 'fd', label: 'Fully diluted', hint: 'F' }, { value: 'os', label: 'Outstanding', hint: 'F' }]} onchange={(v) => router.setQuery({ basis: v === 'os' ? 'os' : null })} />
        {#if view === 'stakeholder'}
          <span class="ml-1"><Checkbox id="incl-safes" label="Include SAFEs (as-converted estimate)" bind:checked={includeSafes} /></span>
        {/if}
        <div class="ml-auto flex items-center gap-2">
          {#if view === 'stakeholder'}
            <label class="input input-sm flex w-56 items-center gap-2" for="ct-search">
              <Search size={14} strokeWidth={1.6} class="text-text-muted" aria-hidden="true" />
              <span class="vh">Filter stakeholders</span>
              <input id="ct-search" data-page-search bind:value={q} placeholder="Filter stakeholders  /" class="w-full bg-transparent text-sm outline-none placeholder:text-text-muted" />
            </label>
          {/if}
          <Button variant="ghost" size="sm" icon={Rows3} aria-pressed={density.compact} onclick={() => density.toggle()}>{density.compact ? 'Compact' : 'Comfortable'}</Button>
        </div>
      </div>

      {#if c}
        <div class="mt-1 grid grid-cols-[minmax(0,1fr)_auto] items-end gap-4">
          <TimelineScrubber events={c.timeline.events} first={c.timeline.firstTxDate ?? today} {today} value={asOf} oninput={scrubTo} onsettle={settle} />
          <div class="pb-6">
            <label for="asof-date" class="field-label">As of</label>
            <input
              id="asof-date"
              type="date"
              class="input input-sm num w-40"
              min={c.timeline.firstTxDate ?? undefined}
              max={today}
              value={asOf}
              aria-describedby={beforeFirst ? 'asof-err' : undefined}
              onchange={(e) => {
                const v = e.currentTarget.value;
                if (v && v <= today) {
                  scrubTo(v);
                  settle(v);
                }
              }}
            />
          </div>
        </div>
      {:else}
        <Skeleton h="44px" class="my-3" />
      {/if}
    </section>

    {#if notToday}
      <Banner tone="info">Viewing as of <b class="num">{fmtDate(asOf)}</b>. Transactions after this date are hidden. <button class="font-semibold text-accent hover:underline" onclick={() => (scrubTo(today), settle(today))}>Back to today</button></Banner>
    {/if}
    {#if cap.stale}<Banner tone="warn">Showing data from {cap.loadedAt ? cap.loadedAt.toLocaleTimeString() : 'earlier'}. Couldn’t refresh — <button class="font-semibold underline" onclick={cap.reload}>Retry</button></Banner>{/if}

    {#if beforeFirst}
      <div class="panel" id="asof-err">
        <EmptyState compact title="Nothing on the books on {fmtDate(asOf)}" body="The first transaction is dated {fmtDate(c?.timeline.firstTxDate)}.">
          {#snippet actions()}<Button variant="primary" onclick={() => c?.timeline.firstTxDate && scrubTo(c.timeline.firstTxDate)}>Jump to {fmtDate(c?.timeline.firstTxDate)}</Button>{/snippet}
        </EmptyState>
      </div>
    {:else}
      {#if view === 'stakeholder' && c}
        <div class="panel px-4 py-3"><OwnershipBar segments={barSegs} label="Ownership {basis === 'fd' ? 'fully diluted' : 'outstanding'} as of {fmtDate(asOf)}" /></div>
      {/if}

      <section class="panel overflow-auto" aria-busy={cap.loading || cap.refreshing}>
        {#if view === 'stakeholder'}
          <table class="tbl {density.compact ? 'dense' : ''}" role="grid" aria-rowcount={filtered.length} use:grid={{ onopen: (r) => r.dataset.href && router.navigate(r.dataset.href) }}>
            <caption class="vh">Cap table by stakeholder, {basis === 'fd' ? 'fully diluted' : 'outstanding'}, as of {fmtDate(asOf)}</caption>
            <thead>
              <tr>
                <th scope="col">Stakeholder</th>
                {#each commons as k (k.shareClassId)}<th scope="col" class="r">{k.name}</th>{/each}
                {#each preferred as k (k.shareClassId)}<th scope="col" class="r">{k.name.replace(' Preferred', '')}<span class="grp">Preferred · as-converted</span></th>{/each}
                {#if basis === 'fd'}<th scope="col" class="r">Options<span class="grp">vested / unvested</span></th>{/if}
                {#if includeSafes}<th scope="col" class="r">SAFEs<span class="grp">est., not in total</span></th>{/if}
                <th scope="col" class="r">{basis === 'fd' ? 'FD shares' : 'Shares'}</th>
                <th scope="col" class="r">{basis === 'fd' ? 'FD %' : 'OS %'}</th>
                {#if prevCap}<th scope="col" class="r">Δ<span class="grp">vs {fmtDate(prevCap.asOf)}</span></th>{/if}
              </tr>
            </thead>
            <tbody>
              {#if cap.loading && !c}
                {#each Array.from({ length: 10 }, (_, i) => i) as i (i)}
                  <tr><td><Skeleton w="{40 + ((i * 13) % 30)}%" /></td><td><Skeleton w="60%" class="ml-auto" /></td><td><Skeleton w="50%" class="ml-auto" /></td><td><Skeleton w="45%" class="ml-auto" /></td><td><Skeleton w="55%" class="ml-auto" /></td></tr>
                {/each}
              {:else if c}
                {#each grouped as { g, rows } (g)}
                  {@const gShares = rows.reduce((a, r) => a + sharesOf(r), 0)}
                  {@const gRow = c.groups.find((x) => x.group === g)}
                  <tr class="group-row">
                    <td colspan="1">
                      <button type="button" class="inline-flex items-center gap-1.5 text-xs font-semibold tracking-[0.04em] text-text-muted uppercase" aria-expanded={!collapsed[g]} onclick={() => (collapsed[g] = !collapsed[g])}>
                        {#if collapsed[g]}<ChevronRight size={14} strokeWidth={1.6} />{:else}<ChevronDown size={14} strokeWidth={1.6} />{/if}
                        {GROUP_LABEL[g]} <span class="num font-normal normal-case">({rows.length})</span>
                      </button>
                    </td>
                    <td colspan={commons.length + preferred.length + (basis === 'fd' ? 1 : 0) + (includeSafes ? 1 : 0)}></td>
                    <td class="r text-text-muted">{fmtShares(gShares)}</td>
                    <td class="r text-text-muted">{gRow ? fmtPct(pctOf(gRow)) : ''}</td>
                    {#if prevCap}<td></td>{/if}
                  </tr>
                  {#if !collapsed[g]}
                    {#each rows as r (r.stakeholderId)}
                      {@const pp = prevPct(r.stakeholderId)}
                      <tr data-row data-href={cpath(cid, `/stakeholders/${r.stakeholderId}`)} class="clickable" tabindex="-1" onclick={(e) => !(e.target as HTMLElement).closest('.explainable, a') && router.navigate(cpath(cid, `/stakeholders/${r.stakeholderId}`))}>
                        <td>
                          <span class="flex items-center gap-2.5 pl-5">
                            <Swatch index={paletteIndex(palette, seriesKey(r.group, r.stakeholderId))} />
                            <a href={cpath(cid, `/stakeholders/${r.stakeholderId}`)} class="font-semibold no-underline hover:underline" tabindex="-1">{r.name}</a>
                            <span class="tag">{KIND_LABEL[r.kind]}</span>
                          </span>
                        </td>
                        {#each commons as k (k.shareClassId)}{@const v = holdingOf(r, k.shareClassId)}<td class="r">{#if v}{fmtShares(v)}{:else}<span class="dash">—</span>{/if}</td>{/each}
                        {#each preferred as k (k.shareClassId)}{@const v = holdingOf(r, k.shareClassId)}<td class="r">{#if v}{fmtShares(v)}{:else}<span class="dash">—</span>{/if}</td>{/each}
                        {#if basis === 'fd'}
                          <td class="r">{#if r.options.outstanding}{fmtShares(r.options.vested)} <span class="text-text-muted">/ {fmtShares(r.options.unvested)}</span>{:else}<span class="dash">—</span>{/if}</td>
                        {/if}
                        {#if includeSafes}<td class="r">{#if r.safeEstimateShares}<Num value={fmtShares(r.safeEstimateShares)} id={hid(r.stakeholderId, 'safeEstimate')} context="{r.name} SAFE estimate" /> <span class="text-2xs text-text-muted">est.</span>{:else}<span class="dash">—</span>{/if}</td>{/if}
                        <td class="r" data-primary><Num value={fmtShares(sharesOf(r))} id={hid(r.stakeholderId, basis === 'fd' ? 'fdShares' : 'osShares')} context="{r.name} shares" /></td>
                        <td class="r"><Num value={pctMap.get(r.stakeholderId) ?? fmtPct(pctOf(r))} id={hid(r.stakeholderId, basis === 'fd' ? 'fdPct' : 'osPct')} context="{r.name} ownership" /></td>
                        {#if prevCap}
                          {@const d = pp === null ? null : Rational.from(pctOf(r)).sub(pp)}
                          <td class="r delta-{deltaTone(d)}">{d ? fmtPts(d) : ''}</td>
                        {/if}
                      </tr>
                    {/each}
                  {/if}
                {:else}
                  <tr><td colspan="9" class="!h-16 text-center text-text-muted">No stakeholders match “{q}”. <button class="font-semibold text-accent hover:underline" onclick={() => (q = '')}>Clear search</button></td></tr>
                {/each}
                {#if basis === 'fd' && c.totals.poolAvailable > 0 && !q}
                  <tr class="group-row"><td colspan={2 + commons.length + preferred.length + (includeSafes ? 1 : 0) + (prevCap ? 1 : 0) + 2}><span class="text-xs font-semibold tracking-[0.04em] text-text-muted uppercase">Option pool (available)</span></td></tr>
                  <tr>
                    <td><span class="flex items-center gap-2.5 pl-5"><Swatch index="pool" /><span class="font-semibold">{c.pools[0]?.name ?? 'Option pool'}</span><span class="text-xs text-text-muted">unallocated</span></span></td>
                    {#each [...commons, ...preferred] as k (k.shareClassId)}<td class="r"><span class="dash">—</span></td>{/each}
                    <td class="r"><span class="dash">—</span></td>
                    {#if includeSafes}<td class="r"><span class="dash">—</span></td>{/if}
                    <td class="r"><Num value={fmtShares(c.totals.poolAvailable)} id="captable:{asOf}:total:poolAvailable" context="option pool available" /></td>
                    <td class="r">{pctMap.get('pool')}</td>
                    {#if prevCap}<td></td>{/if}
                  </tr>
                {/if}
              {/if}
            </tbody>
            {#if c}
              <tfoot>
                <tr>
                  <td>Total {basis === 'fd' ? 'fully diluted' : 'outstanding'} <span class="font-normal text-text-muted">· {c.stakeholders.filter((r) => sharesOf(r) > 0).length} holders</span></td>
                  {#each commons as k (k.shareClassId)}<td class="r">{fmtShares(k.asConvertedShares)}</td>{/each}
                  {#each preferred as k (k.shareClassId)}<td class="r">{fmtShares(k.asConvertedShares)}</td>{/each}
                  {#if basis === 'fd'}<td class="r">{fmtShares(c.totals.optionsOutstanding)}</td>{/if}
                  {#if includeSafes}<td class="r">{fmtShares(c.totals.safeEstimateShares)}</td>{/if}
                  <td class="r"><Num value={fmtShares(totalShares)} id="captable:{asOf}:total:{basis === 'fd' ? 'fdShares' : 'osShares'}" context="total shares" /></td>
                  <td class="r">100.00%</td>
                  {#if prevCap}<td></td>{/if}
                </tr>
              </tfoot>
            {/if}
          </table>
        {:else}
          <table class="tbl {density.compact ? 'dense' : ''}">
            <caption class="vh">Cap table by share class as of {fmtDate(asOf)}</caption>
            <thead>
              <tr>
                <th scope="col">Class</th><th scope="col">Kind</th><th scope="col" class="r">Authorized</th><th scope="col" class="r">Issued</th><th scope="col" class="r">Outstanding<span class="grp">as-converted</span></th><th scope="col" class="r">Options out.</th><th scope="col" class="r">Pool available</th><th scope="col" class="r">FD shares</th><th scope="col" class="r">{basis === 'fd' ? 'FD %' : 'OS %'}</th><th scope="col" class="r">Liq. pref</th><th scope="col" class="r">Seniority</th>
              </tr>
            </thead>
            <tbody>
              {#if !c}
                {#each [0, 1, 2] as i (i)}<tr><td colspan="11"><Skeleton /></td></tr>{/each}
              {:else}
                {#each c.classes as k, i (k.shareClassId)}
                  <tr>
                    <td><span class="flex items-center gap-2.5"><Swatch index={k.kind === 'option_pool' ? 'pool' : i} /><a class="font-semibold no-underline hover:underline" href={cpath(cid, `/classes/${k.shareClassId}`)}>{k.name}</a></span></td>
                    <td class="muted">{k.kind === 'option_pool' ? 'Option pool' : k.kind === 'preferred' ? 'Preferred' : 'Common'}</td>
                    <td class="r">{fmtShares(k.authorized)}</td>
                    <td class="r">{k.kind === 'option_pool' ? '—' : fmtShares(k.issued)}</td>
                    <td class="r">{k.kind === 'option_pool' ? '—' : fmtShares(k.asConvertedShares)}</td>
                    <td class="r">{k.optionsOutstanding ? fmtShares(k.optionsOutstanding) : '—'}</td>
                    <td class="r">{k.poolAvailable ? fmtShares(k.poolAvailable) : '—'}</td>
                    <td class="r"><Num value={fmtShares(k.fdShares)} id="captable:{asOf}:class:{k.shareClassId}:fdShares" context="{k.name} fully diluted shares" /></td>
                    <td class="r"><Num value={fmtPct(basis === 'fd' ? k.fdPct : k.osPct)} id="captable:{asOf}:class:{k.shareClassId}:{basis === 'fd' ? 'fdPct' : 'osPct'}" context="{k.name} ownership" /></td>
                    <td class="r">{#if k.liquidationPreference !== '0.00'}<Num value={fmtMoney(k.liquidationPreference)} id="captable:{asOf}:class:{k.shareClassId}:liquidationPreference" context="{k.name} liquidation preference" />{:else}<span class="dash">—</span>{/if}</td>
                    <td class="r">{k.seniority ?? '—'}</td>
                  </tr>
                {/each}
              {/if}
            </tbody>
            {#if c}
              <tfoot><tr><td colspan="7">Total</td><td class="r">{fmtShares(c.totals.fullyDilutedShares)}</td><td class="r">100.00%</td><td class="r">{fmtMoney(c.totals.liquidationPreference)}</td><td></td></tr></tfoot>
            {/if}
          </table>
        {/if}
      </section>
      {#if c}
        <p class="text-xs text-text-muted">Fully diluted = issued shares (preferred as-converted) + options outstanding + pool available. SAFEs are excluded{c.totals.safeEstimateShares ? ` (est. ${fmtShares(c.totals.safeEstimateShares)} shares if converted at their caps)` : ''}. Computed by engine <span class="num">{c.engineVersion}</span>.</p>
      {/if}
    {/if}
  {/if}
</div>
