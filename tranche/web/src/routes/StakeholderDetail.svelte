<script lang="ts">
  import Plus from '@lucide/svelte/icons/plus';
  import Pencil from '@lucide/svelte/icons/pencil';
  import ArrowRightLeft from '@lucide/svelte/icons/arrow-right-left';
  import List from '@lucide/svelte/icons/list';
  import UserX from '@lucide/svelte/icons/user-x';
  import Button from '../lib/components/Button.svelte';
  import Num from '../lib/components/Num.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Swatch from '../lib/components/Swatch.svelte';
  import VestingChart from '../lib/charts/VestingChart.svelte';
  import StakeholderDrawer from '../lib/ledger/StakeholderDrawer.svelte';
  import { resource } from '../lib/stores/resource.svelte';
  import { getCap, getGrants, getSafes, getStakeholders, keys } from '../lib/data';
  import { api, unwrap } from '../lib/api/client';
  import { session, seriesKey } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { KIND_LABEL, paletteIndex } from '../lib/model';
  import { txMeta } from '../lib/txtypes';
  import { fmtDate, fmtMoney, fmtPct, fmtPrice, fmtShares, fmtSharesSigned, todayISO } from '../lib/format';
  import { addMonths, formatISO, parseDate } from '../lib/engine/vesting';

  const cid = $derived(router.route.params.cid as string);
  const sid = $derived(router.route.params.sid as string);
  const today = todayISO();

  const detail = resource(
    () => `stakeholder:${cid}:${sid}`,
    async () => unwrap(api.GET('/companies/{companyId}/stakeholders/{stakeholderId}', { params: { path: { companyId: cid, stakeholderId: sid } } })),
  );
  const cap = resource(() => keys.cap(cid, today), () => getCap(cid));
  const grants = resource(() => keys.grants(cid, sid, 'all', true), () => getGrants(cid, { stakeholderId: sid, schedule: true }));
  const safes = resource(() => keys.safes(cid, 'all', sid), () => getSafes(cid, 'all', sid));
  const people = resource(() => keys.stakeholders(cid), () => getStakeholders(cid));
  const activity = resource(
    () => `tx:${cid}:sh:${sid}`,
    async () => (await unwrap(api.GET('/companies/{companyId}/transactions', { params: { path: { companyId: cid }, query: { stakeholderId: sid, limit: 20, status: 'all' } } }))).items,
  );

  const d = $derived(detail.data);
  const row = $derived(cap.data?.stakeholders.find((r) => r.stakeholderId === sid) ?? null);
  $effect(() =>
    page.set({
      crumbs: [{ label: session.company?.name ?? '' }, { label: 'Stakeholders', href: cpath(cid, '/stakeholders') }, { label: d?.name ?? '…' }],
      title: d?.name ?? 'Stakeholder',
    }),
  );

  let selected = $state<string>('all');
  const gs = $derived(grants.data ?? []);
  const chart = $derived.by(() => {
    const list = selected === 'all' ? gs.filter((g) => g.status !== 'cancelled') : gs.filter((g) => g.id === selected);
    if (!list.length) return null;
    const dates = new Set<string>();
    for (const g of list) for (const p of g.schedule ?? []) dates.add(p.date);
    const sorted = [...dates].sort();
    const vestedAt = (g: (typeof list)[number], dt: string) => {
      let v = 0;
      for (const p of g.schedule ?? []) if (p.date <= dt) v = p.vested;
      return v;
    };
    const pts = sorted.map((dt) => ({ date: dt, vested: list.reduce((a, g) => a + vestedAt(g, dt), 0) }));
    const total = list.reduce((a, g) => a + g.quantity - g.cancelled, 0);
    const first = list[0];
    const cliff = first && first.vesting.cliffMonths > 0 && list.length === 1 ? formatISO(addMonths(parseDate(first.vesting.startDate), first.vesting.cliffMonths)) : null;
    const vestedToday = list.reduce((a, g) => a + g.vested, 0);
    const label =
      list.length === 1 && first
        ? `Vesting for grant of ${fmtShares(first.quantity)} options: ${first.vesting.cliffMonths ? `${fmtShares(Math.floor((first.quantity * first.vesting.cliffMonths) / first.vesting.months))} vested at cliff on ${fmtDate(cliff)}, then ` : ''}monthly until ${fmtDate(formatISO(addMonths(parseDate(first.vesting.startDate), first.vesting.months)))}. ${fmtShares(vestedToday)} vested today.`
        : `Vesting across ${list.length} grants totalling ${fmtShares(total)} options. ${fmtShares(vestedToday)} vested today.`;
    return { pts, total, cliff, label, exercises: list.flatMap((g) => g.exercises.map((e) => ({ date: e.date, quantity: e.quantity }))) };
  });

  const notFound = $derived(detail.error?.status === 404);
  const nameOf = (id: unknown) => (typeof id === 'string' ? (people.data?.find((p) => p.id === id)?.name ?? '—') : '—');
  let editing = $state(false);
  let more = $state(false);
  const vestedOpts = $derived(row?.options.vested ?? 0);
  const color = $derived(row ? paletteIndex(session.palette, seriesKey(row.group, sid)) : null);
</script>

<div class="mx-auto max-w-[1280px] space-y-3 px-6 py-5">
  {#if notFound}
    <h1 tabindex="-1" class="vh">Stakeholder not found</h1>
    <div class="panel">
      <EmptyState icon={UserX} title="This stakeholder doesn’t exist or was removed.">
        {#snippet actions()}<Button variant="primary" href={cpath(cid, '/stakeholders')}>Back to stakeholders</Button>{/snippet}
      </EmptyState>
    </div>
  {:else if detail.error}
    <ErrorCard what="this stakeholder" error={detail.error} onretry={detail.reload} overviewHref={cpath(cid)} />
  {:else}
    <div class="flex flex-wrap items-end gap-4">
      <div class="min-w-0">
        <p class="caps-label">{d ? KIND_LABEL[d.kind] : 'Stakeholder'}{d?.externalId ? ` · ${d.externalId}` : ''}</p>
        {#if d}
          <h1 tabindex="-1" class="page-title mt-0.5 flex items-center gap-3 outline-none"><Swatch index={color} size={14} />{d.name}</h1>
          <p class="mt-1 text-sm text-text-muted">{d.email ?? 'No email'} · last activity {fmtDate(d.lastActivityDate)}</p>
        {:else}
          <Skeleton w="260px" h="30px" class="mt-1" /><Skeleton w="200px" h="12px" class="mt-2" />
        {/if}
      </div>
      <div class="ml-auto flex flex-wrap gap-2">
        <Button icon={Plus} href={cpath(cid, `/ledger/new?type=issue_shares&stakeholder=${sid}`)}>Issue shares</Button>
        <Button variant="primary" icon={Plus} href={cpath(cid, `/ledger/new?type=grant_options&stakeholder=${sid}`)}>Grant options</Button>
        <div class="relative">
          <Button aria-haspopup="menu" aria-expanded={more} onclick={() => (more = !more)}>More ▾</Button>
          {#if more}
            <div role="menu" tabindex="-1" class="absolute top-full right-0 z-30 mt-1 w-48 rounded-md border border-border bg-surface-raised py-1 text-sm shadow-md" onfocusout={(e) => !(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node) && (more = false)}>
              <a role="menuitem" class="flex items-center gap-2 px-3 py-1.5 no-underline hover:bg-surface-hover" href={cpath(cid, `/ledger/new?type=transfer&stakeholder=${sid}`)}><ArrowRightLeft size={14} strokeWidth={1.6} />Transfer</a>
              <button role="menuitem" type="button" class="flex w-full items-center gap-2 px-3 py-1.5 text-left hover:bg-surface-hover" onclick={() => ((more = false), (editing = true))}><Pencil size={14} strokeWidth={1.6} />Edit details</button>
              <a role="menuitem" class="flex items-center gap-2 px-3 py-1.5 no-underline hover:bg-surface-hover" href={cpath(cid, `/ledger?stakeholder=${sid}`)}><List size={14} strokeWidth={1.6} />View in ledger</a>
            </div>
          {/if}
        </div>
      </div>
    </div>

    <!-- Summary tiles -->
    <div class="panel grid grid-cols-2 md:grid-cols-5">
      {#each [{ k: 'fd', t: 'FD shares' }, { k: 'pct', t: 'FD %' }, { k: 'os', t: 'Outstanding shares' }, { k: 'vested', t: 'Vested options' }, { k: 'value', t: 'Value at last PPS' }] as tile, i (tile.k)}
        <section class="border-border px-4 py-3 {i < 4 ? 'md:border-r' : ''}" aria-labelledby="st-{tile.k}">
          <h2 id="st-{tile.k}" class="caps-label">{tile.t}</h2>
          {#if !cap.data || !d}
            <Skeleton w="60%" h="20px" class="mt-1.5" />
          {:else if tile.k === 'fd'}
            <p class="kpi-value mt-0.5">{#if row}<Num value={fmtShares(row.fdShares)} id="captable:{today}:holder:{sid}:fdShares" context="fully diluted shares" />{:else}<span class="dash">—</span>{/if}</p>
          {:else if tile.k === 'pct'}
            <p class="kpi-value mt-0.5">{#if row}<Num value={fmtPct(row.fdPct)} id="captable:{today}:holder:{sid}:fdPct" context="fully diluted ownership" />{:else}<span class="dash">—</span>{/if}</p>
          {:else if tile.k === 'os'}
            <p class="kpi-value mt-0.5">{#if row}<Num value={fmtShares(row.osShares)} id="captable:{today}:holder:{sid}:osShares" context="outstanding shares" />{:else}<span class="dash">—</span>{/if}</p>
          {:else if tile.k === 'vested'}
            <p class="kpi-value mt-0.5">{row?.options.outstanding ? fmtShares(vestedOpts) : '—'}</p>
            {#if row?.options.outstanding}<p class="text-xs text-text-muted">of <span class="num">{fmtShares(row.options.outstanding)}</span> outstanding</p>{/if}
          {:else}
            {#if d.illustrativeValue}
              <p class="kpi-value mt-0.5"><Num value={fmtMoney(d.illustrativeValue.amount)} id="stakeholder:{sid}:{today}:illustrativeValue" context="illustrative value" /></p>
              <p class="text-xs text-text-muted">Illustrative at {fmtPrice(d.illustrativeValue.pricePerShare)}/share from {d.illustrativeValue.source}</p>
            {:else}<p class="kpi-value dash mt-0.5">—</p>{/if}
          {/if}
        </section>
      {/each}
    </div>

    {#if d && d.holdings.length === 0 && gs.length === 0 && (safes.data ?? []).length === 0 && !grants.loading && !safes.loading}
      <div class="panel">
        <EmptyState title="{d.name} doesn’t hold anything yet.">
          {#snippet actions()}<Button variant="primary" href={cpath(cid, `/ledger/new?type=grant_options&stakeholder=${sid}`)}>Grant options</Button><Button href={cpath(cid, `/ledger/new?type=issue_shares&stakeholder=${sid}`)}>Issue shares</Button>{/snippet}
        </EmptyState>
      </div>
    {/if}

    <div class="grid gap-3 lg:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)]">
      <div class="space-y-3">
        <!-- Grants + vesting -->
        {#if gs.length}
          <section class="panel p-4" aria-labelledby="vest-h">
            <header class="flex flex-wrap items-center gap-3">
              <h2 id="vest-h" class="text-sm font-semibold">Vesting</h2>
              {#if gs.length > 1}
                <Segmented compact label="Grant shown" bind:value={selected} class="ml-auto" options={[{ value: 'all', label: 'All grants' }, ...gs.map((g) => ({ value: g.id, label: `#${g.seq}` }))]} />
              {/if}
            </header>
            {#if chart}
              <div class="mt-3"><VestingChart points={chart.pts} total={chart.total} {today} cliffDate={chart.cliff} exercises={chart.exercises} label={chart.label} /></div>
            {/if}
          </section>
          {#each gs as g (g.id)}
            {@const pct = (n: number) => `${((n / Math.max(1, g.quantity)) * 100).toFixed(2)}%`}
            <article class="panel p-4" aria-labelledby="g-{g.id}">
              <header class="flex flex-wrap items-baseline gap-x-3">
                <h3 id="g-{g.id}" class="text-sm font-semibold"><span class="num">{fmtShares(g.quantity)}</span> options @ <span class="num">{fmtPrice(g.strikePrice)}</span></h3>
                <span class="text-xs text-text-muted">granted {fmtDate(g.grantDate)} · {g.optionType.toUpperCase()} · #{g.seq}</span>
                <span class="tag ml-auto {g.status === 'outstanding' ? 'tag-ok' : g.status === 'cancelled' ? 'tag-danger' : ''}">{g.status.replace('_', ' ')}</span>
              </header>
              <div class="mt-3 flex h-2.5 overflow-hidden rounded-xs bg-surface-sunken" role="img" aria-label="Exercised {fmtShares(g.exercised)}, vested {fmtShares(g.exercisable)}, unvested {fmtShares(g.unvested)}, cancelled {fmtShares(g.cancelled)}">
                <span class="bg-text" style="width:{pct(g.exercised)}"></span>
                <span class="bg-viz-1" style="width:{pct(g.exercisable)}"></span>
                <span class="hatch-pool" style="width:{pct(g.unvested)}"></span>
                <span class="bg-danger opacity-40" style="width:{pct(g.cancelled)}"></span>
              </div>
              <dl class="mt-2 grid grid-cols-2 gap-x-4 gap-y-1 text-xs sm:grid-cols-4">
                <div class="flex items-center gap-1.5"><dt class="flex items-center gap-1.5 text-text-muted"><span class="swatch bg-text" aria-hidden="true"></span>Exercised</dt><dd class="num ml-auto">{fmtShares(g.exercised)}</dd></div>
                <div class="flex items-center gap-1.5"><dt class="flex items-center gap-1.5 text-text-muted"><span class="swatch bg-viz-1" aria-hidden="true"></span>Vested</dt><dd class="num ml-auto"><Num value={fmtShares(g.exercisable)} id="grant:{g.id}:{today}:exercisable" context="vested and unexercised" /></dd></div>
                <div class="flex items-center gap-1.5"><dt class="flex items-center gap-1.5 text-text-muted"><span class="swatch swatch-pool" aria-hidden="true"></span>Unvested</dt><dd class="num ml-auto">{fmtShares(g.unvested)}</dd></div>
                <div class="flex items-center gap-1.5"><dt class="flex items-center gap-1.5 text-text-muted"><span class="swatch bg-danger opacity-40" aria-hidden="true"></span>Cancelled</dt><dd class="num ml-auto">{fmtShares(g.cancelled)}</dd></div>
              </dl>
              <p class="mt-2 text-xs text-text-muted">{g.vesting.months}-month vesting, {g.vesting.cliffMonths ? `${g.vesting.cliffMonths}-month cliff` : 'no cliff'}, {g.vesting.frequency} · expires {fmtDate(g.expirationDate)}</p>
              {#if g.status === 'outstanding'}
                <div class="mt-3 flex flex-wrap gap-2">
                  <Button size="sm" disabledReason={g.exercisable === 0 ? 'No vested options to exercise yet' : null} href={cpath(cid, `/ledger/new?type=exercise&grant=${g.id}`)}>Exercise</Button>
                  <Button size="sm" href={cpath(cid, `/ledger/new?type=cancel&grant=${g.id}`)}>Cancel</Button>
                  <Button size="sm" variant="ghost" href={cpath(cid, `/ledger/${g.id}`)}>View in ledger</Button>
                </div>
              {/if}
            </article>
          {/each}
        {:else if grants.loading}
          <div class="panel p-4"><Skeleton h="160px" /></div>
        {/if}
      </div>

      <div class="space-y-3">
        <!-- Holdings -->
        <section class="panel overflow-hidden" aria-labelledby="hold-h">
          <h2 id="hold-h" class="px-4 pt-3.5 pb-2 text-sm font-semibold">Holdings</h2>
          <table class="tbl dense">
            <thead><tr><th scope="col">Class</th><th scope="col" class="r">Shares</th><th scope="col">Acquired via</th><th scope="col" class="r">Cost basis</th></tr></thead>
            <tbody>
              {#if !d}
                <tr><td colspan="4"><Skeleton /></td></tr>
              {:else if d.holdings.length === 0}
                <tr><td colspan="4" class="text-center text-text-muted">No shares held.</td></tr>
              {:else}
                {#each d.holdings as h (h.shareClass.id)}
                  <tr>
                    <td class="font-medium">{h.shareClass.name}</td>
                    <td class="r">{fmtShares(h.shares)}</td>
                    <td class="text-xs">{#each h.lots as l, i (l.transactionId)}{i ? ', ' : ''}<a class="text-accent hover:underline" href={cpath(cid, `/ledger/${l.transactionId}`)}>#{l.seq}</a>{/each}</td>
                    <td class="r">{fmtMoney(h.costBasis, { dp: 2 })}</td>
                  </tr>
                {/each}
              {/if}
            </tbody>
          </table>
        </section>

        <!-- SAFEs -->
        {#if (safes.data ?? []).length}
          <section class="panel p-4" aria-labelledby="safes-h">
            <h2 id="safes-h" class="text-sm font-semibold">SAFEs</h2>
            <ul class="mt-2 divide-y divide-border text-sm">
              {#each safes.data ?? [] as s (s.id)}
                <li class="py-2">
                  <div class="flex items-baseline gap-2"><span class="num font-medium">{fmtMoney(s.principal)}</span><span class="text-xs text-text-muted">cap {fmtMoney(s.valuationCap)}{s.discount ? ` · ${fmtPct(s.discount, 0)} discount` : ''}</span>
                    <span class="tag ml-auto {s.status === 'outstanding' ? 'tag-warn' : 'tag-ok'}">{s.status === 'outstanding' ? 'Outstanding' : `Converted #${s.conversion?.seq}`}</span></div>
                  {#if s.estimate}<p class="mt-1 text-xs text-text-muted">Est. conversion <Num value={fmtShares(s.estimate.shares)} id="safe:{s.id}:{today}:estimate" context="SAFE as-converted estimate" /> shares ({fmtPct(s.estimate.ownership)}) at the cap</p>{/if}
                  {#if s.conversion}<p class="mt-1 text-xs text-text-muted">Converted {fmtDate(s.conversion.date)} into {s.conversion.shareClass.name}: <span class="num">{fmtShares(s.conversion.shares)}</span> shares at <span class="num">{fmtPrice(s.conversion.conversionPrice)}</span></p>{/if}
                  {#if s.status === 'outstanding'}<div class="mt-2"><Button size="sm" href={cpath(cid, `/ledger/new?type=convert&safe=${s.id}`)}>Convert</Button></div>{/if}
                </li>
              {/each}
            </ul>
          </section>
        {/if}

        <!-- Activity -->
        <section class="panel p-4" aria-labelledby="act-h">
          <header class="flex items-center"><h2 id="act-h" class="text-sm font-semibold">Activity</h2><a class="ml-auto text-xs font-semibold text-accent hover:underline" href={cpath(cid, `/ledger?stakeholder=${sid}`)}>View in ledger →</a></header>
          {#if activity.loading}
            <div class="mt-2 space-y-2"><Skeleton h="14px" /><Skeleton h="14px" /></div>
          {:else if !(activity.data ?? []).length}
            <p class="mt-2 text-sm text-text-muted">No transactions.</p>
          {:else}
            <ul class="mt-1 divide-y divide-border">
              {#each activity.data ?? [] as t (t.id)}
                <li>
                  <a href={cpath(cid, `/ledger/${t.id}`)} class="-mx-2 flex items-center gap-3 rounded-sm px-2 py-1.5 text-sm no-underline hover:bg-surface-hover {t.status === 'voided' ? 'text-text-muted line-through' : ''}">
                    <span class="num w-8 text-xs text-text-muted">#{t.seq}</span>
                    <span class="num w-24 text-xs text-text-muted">{fmtDate(t.effectiveDate)}</span>
                    <span class="flex-1 truncate">{txMeta(t.type).label}{t.type === 'transfer' ? ` · ${nameOf((t.input as Record<string, unknown>).toStakeholderId)}` : ''}</span>
                    <span class="num text-xs">{t.derived.quantityDelta ? fmtSharesSigned(t.derived.quantityDelta) : t.derived.amount ? fmtMoney(t.derived.amount) : ''}</span>
                  </a>
                </li>
              {/each}
            </ul>
          {/if}
        </section>
      </div>
    </div>
  {/if}
</div>

{#if editing && d}
  <StakeholderDrawer
    {cid}
    existing={people.data ?? []}
    edit={d}
    onclose={() => (editing = false)}
    onsaved={() => {
      editing = false;
      detail.reload();
    }}
  />
{/if}
