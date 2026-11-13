<script lang="ts">
  import Plus from '@lucide/svelte/icons/plus';
  import Upload from '@lucide/svelte/icons/upload';
  import Download from '@lucide/svelte/icons/download';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import List from '@lucide/svelte/icons/list';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import Button from '../lib/components/Button.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Checkbox from '../lib/components/Checkbox.svelte';
  import TxDrawer from '../lib/ledger/TxDrawer.svelte';
  import { resource } from '../lib/stores/resource.svelte';
  import { getClasses, getStakeholders, keys } from '../lib/data';
  import { api, unwrap, API_BASE, ApiError, ifMatchLedger, type Schemas } from '../lib/api/client';
  import { problemText } from '../lib/api/copy';
  import { invalidate } from '../lib/stores/resource.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { announcer, density, toasts } from '../lib/stores/ui.svelte';
  import { shortcuts } from '../lib/stores/shortcuts.svelte';
  import { commands } from '../lib/stores/commands.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { grid } from '../lib/grid';
  import { TX_TYPES, txMeta, type TxType } from '../lib/txtypes';
  import { fmtDate, fmtMoney, fmtPrice, fmtSharesSigned } from '../lib/format';

  type Tx = Schemas['Transaction'];

  // Post-import banner (flows F14.2): undo = void every row of the batch.
  let confirmUndo = $state(false);
  let undoing = $state(false);
  async function undoImport() {
    const id = router.query.get('imported');
    if (!id) return;
    undoing = true;
    try {
      const res = await unwrap(
        api.POST('/companies/{companyId}/imports/{importId}/undo', { params: { path: { companyId: cid, importId: id }, header: { 'If-Match': ifMatchLedger(cid) } } }),
      );
      session.afterLedgerWrite(cid);
      invalidate(`tx:${cid}`, `captable:${cid}`);
      toasts.success(`Undid the import: voided ${res.voidedTransactions} transactions.`);
      await router.navigate(cpath(cid, '/ledger'), { replace: true });
    } catch (e) {
      toasts.error(e instanceof ApiError ? problemText(e, 'the import') : 'Couldn’t undo the import.');
    } finally {
      undoing = false;
      confirmUndo = false;
    }
  }
  const cid = $derived(router.route.params.cid as string);
  const r = $derived(router.route);
  const qp = $derived(router.query);

  $effect(() => page.set({ crumbs: [{ label: session.company?.name ?? '' }, { label: 'Ledger' }], title: 'Ledger' }));

  // Filters live in the URL.
  const fType = $derived((qp.get('type') && r.name === 'ledger' ? (qp.get('type') as string).split(',') : []) as TxType[]);
  const fStake = $derived(qp.get('stakeholder') ?? '');
  const fClass = $derived(qp.get('class') ?? '');
  const fFrom = $derived(qp.get('from') ?? '');
  const fTo = $derived(qp.get('to') ?? '');
  const fStatus = $derived<'active' | 'voided' | 'all'>((qp.get('status') as 'active' | 'voided' | 'all') ?? 'active');
  const fQ = $derived(qp.get('q') ?? '');
  const fImport = $derived(qp.get('imported') ?? '');
  let qText = $state(router.query.get('q') ?? '');
  const rangeErr = $derived(fFrom && fTo && fTo < fFrom ? 'The ‘to’ date must be on or after the ‘from’ date.' : null);
  const anyFilter = $derived(fType.length > 0 || !!fStake || !!fClass || !!fFrom || !!fTo || fStatus !== 'active' || !!fQ || !!fImport);

  const listKey = $derived(`tx:${cid}:list:${fType.join(',')}:${fStake}:${fClass}:${fFrom}:${fTo}:${fStatus}:${fQ}:${fImport}`);
  let extra = $state<Tx[]>([]);
  let cursor = $state<string | null>(null);
  let loadingMore = $state(false);
  const query = () => ({
    ...(fType.length ? { type: fType } : {}),
    ...(fStake ? { stakeholderId: fStake } : {}),
    ...(fClass ? { shareClassId: fClass } : {}),
    ...(fFrom ? { from: fFrom } : {}),
    ...(fTo && !rangeErr ? { to: fTo } : {}),
    ...(fQ ? { q: fQ } : {}),
    ...(fImport ? { importId: fImport } : {}),
    status: fStatus,
    limit: 50,
  });
  const list = resource(
    () => (rangeErr ? null : listKey),
    async () => {
      const p = await unwrap(api.GET('/companies/{companyId}/transactions', { params: { path: { companyId: cid }, query: query() } }));
      extra = [];
      cursor = p.nextCursor;
      return p;
    },
    { keepPrevious: true },
  );
  const people = resource(() => keys.stakeholders(cid), () => getStakeholders(cid));
  const classes = resource(() => keys.classes(cid), () => getClasses(cid));
  const rows = $derived([...(list.data?.items ?? []), ...extra]);

  async function loadMore() {
    if (!cursor) return;
    loadingMore = true;
    try {
      const p = await unwrap(api.GET('/companies/{companyId}/transactions', { params: { path: { companyId: cid }, query: { ...query(), cursor } } }));
      extra = [...extra, ...p.items];
      cursor = p.nextCursor;
      announcer.say(`Loaded ${p.items.length} more transactions`);
    } catch {
      toasts.error('Couldn’t load more transactions. Try again.');
    } finally {
      loadingMore = false;
    }
  }

  const nameOf = (id: unknown) => (typeof id === 'string' ? (people.data?.find((p) => p.id === id)?.name ?? '—') : '—');
  const classOf = (id: unknown) => (typeof id === 'string' ? (classes.data?.find((c) => c.id === id)?.name ?? '') : '');
  function who(t: Tx): string {
    const i = t.input as Record<string, unknown>;
    if (t.type === 'transfer') return `${nameOf(i.fromStakeholderId)} → ${nameOf(i.toStakeholderId)}`;
    if (t.type === 'authorize_pool') return '—';
    if (i.stakeholderId) return nameOf(i.stakeholderId);
    if (t.type === 'exercise' || t.type === 'cancel') {
      const g = rows.find((x) => x.id === i.grantId);
      return g ? nameOf((g.input as Record<string, unknown>).stakeholderId) : 'Grant holder';
    }
    if (t.type === 'convert') {
      const s = rows.find((x) => x.id === i.safeId);
      return s ? nameOf((s.input as Record<string, unknown>).stakeholderId) : 'SAFE holder';
    }
    return '—';
  }
  function cls(t: Tx): string {
    const i = t.input as Record<string, unknown>;
    if (t.type === 'grant_options' || t.type === 'authorize_pool') return classOf(i.poolClassId);
    if (t.type === 'issue_safe') return 'SAFE';
    if (t.type === 'exercise') return 'Common';
    if (t.type === 'cancel' && i.target === 'options') return 'Options';
    return classOf(i.shareClassId);
  }
  function price(t: Tx): string {
    const i = t.input as Record<string, unknown>;
    if (t.type === 'issue_safe' || t.type === 'convert') return t.derived.amount ? fmtMoney(t.derived.amount) : '—';
    if (typeof i.pricePerShare === 'string') return fmtPrice(i.pricePerShare);
    if (typeof i.strikePrice === 'string') return `${fmtPrice(i.strikePrice)} strike`;
    if (t.derived.amount) return fmtMoney(t.derived.amount);
    return '—';
  }

  // ---------------------------------------------------------------- drawer
  const drawerOpen = $derived(r.name === 'ledger-new' || r.name === 'ledger-tx');
  const drawerType = $derived((qp.get('type') as TxType | null) ?? null);
  const sourceId = $derived(r.name === 'ledger-new' ? qp.get('source') : null);
  const source = resource(
    () => (sourceId ? `tx:${cid}:detail:${sourceId}` : null),
    async () => unwrap(api.GET('/companies/{companyId}/transactions/{transactionId}', { params: { path: { companyId: cid, transactionId: sourceId as string } } })),
  );
  const prefill = $derived.by((): Record<string, string> => {
    const out: Record<string, string> = {};
    if (qp.get('stakeholder')) out.stakeholderId = qp.get('stakeholder') as string;
    if (qp.get('date')) out.effectiveDate = qp.get('date') as string;
    if (qp.get('grant')) out.grantId = qp.get('grant') as string;
    if (qp.get('safe')) out.safeId = qp.get('safe') as string;
    if (sourceId && source.data) {
      for (const [k, v] of Object.entries(source.data.input)) if (v !== null && v !== undefined && k !== 'type' && typeof v !== 'object') out[k] = String(v);
      out.effectiveDate = new Date().toISOString().slice(0, 10);
      delete out.certificateId;
    }
    return out;
  });
  let flashId = $state<string | null>(null);
  function closeDrawer() {
    void router.navigate(cpath(cid, '/ledger'), { force: true });
  }

  // ---------------------------------------------------------------- type picker (`n`)
  let picker = $state(false);
  $effect(() =>
    shortcuts.register({
      n: () => (picker = true),
    }),
  );
  $effect(() => {
    const t = drawerOpen && r.name === 'ledger-tx' ? r.params.txid : null;
    return commands.registerPage(
      t
        ? [{ id: 'void-this', group: 'This page', label: 'Void this transaction', keywords: 'delete remove', run: () => document.querySelector<HTMLElement>('[role="dialog"] .btn-danger')?.click() }]
        : [{ id: 'add-tx', group: 'This page', label: 'Add transaction', hint: 'N', run: () => (picker = true) }],
    );
  });
  function onPickerKey(e: KeyboardEvent) {
    const n = Number(e.key);
    const m = TX_TYPES[n - 1];
    if (m) {
      e.preventDefault();
      picker = false;
      void router.navigate(cpath(cid, `/ledger/new?type=${m.type}`));
    } else if (e.key === 'Escape') {
      e.stopPropagation();
      picker = false;
    }
  }

  // ---------------------------------------------------------------- filters UI
  let typeMenu = $state(false);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  function setSearch(v: string) {
    qText = v;
    if (searchTimer) clearTimeout(searchTimer);
    searchTimer = setTimeout(() => router.setQuery({ q: v.trim() || null }, { replace: true }), 300);
  }
  function toggleType(t: TxType) {
    const next = fType.includes(t) ? fType.filter((x) => x !== t) : [...fType, t];
    router.setQuery({ type: next.join(',') || null });
  }
  const chips = $derived.by(() => {
    const out: { label: string; clear: () => void }[] = [];
    for (const t of fType) out.push({ label: `Type is ${txMeta(t).label}`, clear: () => toggleType(t) });
    if (fStake) out.push({ label: `Stakeholder is ${nameOf(fStake)}`, clear: () => router.setQuery({ stakeholder: null }) });
    if (fClass) out.push({ label: `Class is ${classOf(fClass)}`, clear: () => router.setQuery({ class: null }) });
    if (fFrom) out.push({ label: `From ${fmtDate(fFrom)}`, clear: () => router.setQuery({ from: null }) });
    if (fTo) out.push({ label: `To ${fmtDate(fTo)}`, clear: () => router.setQuery({ to: null }) });
    if (fQ) out.push({ label: `Search “${fQ}”`, clear: () => ((qText = ''), router.setQuery({ q: null })) });
    if (fImport) out.push({ label: 'Imported batch', clear: () => router.setQuery({ imported: null }) });
    return out;
  });
  function clearAll() {
    qText = '';
    void router.navigate(cpath(cid, '/ledger'));
  }

  // ---------------------------------------------------------------- export (F14.1)
  let exporting = $state(false);
  let exportScope = $state<'all' | 'filtered'>('all');
  let includeVoided = $state(true);
  function startExport() {
    if (anyFilter) exporting = true;
    else doExport();
  }
  function doExport() {
    const p = new URLSearchParams();
    if (exportScope === 'filtered') {
      if (fType.length) p.set('type', fType.join(','));
      if (fStake) p.set('stakeholderId', fStake);
      if (fClass) p.set('shareClassId', fClass);
      if (fFrom) p.set('from', fFrom);
      if (fTo) p.set('to', fTo);
      if (fQ) p.set('q', fQ);
    }
    p.set('status', includeVoided ? 'all' : 'active');
    const a = document.createElement('a');
    a.href = `${API_BASE}/companies/${cid}/transactions.csv?${p}`;
    a.setAttribute('download', '');
    document.body.appendChild(a);
    a.click();
    a.remove();
    exporting = false;
    toasts.success(`Exported ${exportScope === 'filtered' ? (list.data?.total ?? rows.length) : 'all'} transactions.`);
  }

  // Row overflow menu
  let menuFor = $state<string | null>(null);
</script>

<div class="mx-auto max-w-[1440px] space-y-3 px-6 py-5">
  <PageHeader title="Ledger" overline="Append-only">
    {#snippet sub()}{#if list.data}<span class="num">{list.data.total}</span> transactions{:else}&nbsp;{/if} · every share, option and SAFE as a dated entry{/snippet}
    {#snippet actions()}
      <Button icon={Upload} href={cpath(cid, '/ledger/import')}>Import</Button>
      <Button icon={Download} onclick={startExport}>Export CSV</Button>
      <div class="relative">
        <Button variant="primary" icon={Plus} kbd="N" aria-haspopup="listbox" aria-expanded={picker} onclick={() => (picker = !picker)}>Add transaction <ChevronDown size={14} strokeWidth={1.8} aria-hidden="true" /></Button>
        {#if picker}
          <!-- svelte-ignore a11y_autofocus -->
          <div
            role="listbox"
            tabindex="-1"
            aria-label="Transaction type"
            autofocus
            class="absolute top-full right-0 z-40 mt-1 w-64 rounded-md border border-border bg-surface-raised py-1 shadow-md outline-none"
            onkeydown={onPickerKey}
            onfocusout={(e) => !(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node) && (picker = false)}
          >
            {#each TX_TYPES as m (m.type)}
              <a role="option" aria-selected="false" href={cpath(cid, `/ledger/new?type=${m.type}`)} class="flex h-8 items-center gap-2.5 px-3 text-sm no-underline hover:bg-surface-hover" onclick={() => (picker = false)}>
                <kbd class="kbd">{m.accel}</kbd>{m.label}
              </a>
            {/each}
          </div>
        {/if}
      </div>
    {/snippet}
  </PageHeader>

  <form role="search" aria-label="Filter transactions" class="panel flex flex-wrap items-end gap-2 px-3 py-2.5" onsubmit={(e) => e.preventDefault()}>
    <label class="input input-sm flex w-60 items-center gap-2" for="tx-q">
      <Search size={14} strokeWidth={1.6} class="text-text-muted" aria-hidden="true" />
      <span class="vh">Search transactions</span>
      <input id="tx-q" data-page-search value={qText} oninput={(e) => setSearch(e.currentTarget.value)} placeholder="Names, certificates, notes  /" class="w-full bg-transparent text-sm outline-none placeholder:text-text-muted" />
    </label>
    <div class="relative">
      <button type="button" class="input input-sm flex items-center gap-2 text-left" aria-haspopup="true" aria-expanded={typeMenu} onclick={() => (typeMenu = !typeMenu)}>
        Type{fType.length ? ` (${fType.length})` : ''}<ChevronDown size={14} strokeWidth={1.6} class="text-text-muted" aria-hidden="true" />
      </button>
      {#if typeMenu}
        <fieldset class="absolute top-full left-0 z-30 mt-1 w-56 rounded-md border border-border bg-surface-raised p-2 shadow-md" onfocusout={(e) => !(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node) && (typeMenu = false)}>
          <legend class="vh">Transaction types</legend>
          {#each TX_TYPES as m (m.type)}
            <div class="py-1"><Checkbox id="ft-{m.type}" label={m.label} checked={fType.includes(m.type)} onchange={() => toggleType(m.type)} /></div>
          {/each}
        </fieldset>
      {/if}
    </div>
    <label class="sr-only" for="f-stake">Stakeholder</label>
    <select id="f-stake" class="input input-sm w-48" value={fStake} onchange={(e) => router.setQuery({ stakeholder: e.currentTarget.value || null })}>
      <option value="">All stakeholders</option>
      {#each people.data ?? [] as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
    </select>
    <label class="sr-only" for="f-class">Share class</label>
    <select id="f-class" class="input input-sm w-44" value={fClass} onchange={(e) => router.setQuery({ class: e.currentTarget.value || null })}>
      <option value="">All classes</option>
      {#each classes.data ?? [] as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
    </select>
    <div class="flex items-center gap-1.5">
      <label for="f-from" class="text-xs text-text-muted">From</label>
      <input id="f-from" type="date" class="input input-sm num w-36" value={fFrom} onchange={(e) => router.setQuery({ from: e.currentTarget.value || null })} />
      <label for="f-to" class="text-xs text-text-muted">to</label>
      <input id="f-to" type="date" class="input input-sm num w-36" value={fTo} aria-invalid={rangeErr ? 'true' : undefined} aria-describedby={rangeErr ? 'f-range-err' : undefined} onchange={(e) => router.setQuery({ to: e.currentTarget.value || null })} />
    </div>
    <div class="ml-auto"><Segmented label="Status" value={fStatus} options={[{ value: 'active', label: 'Active' }, { value: 'voided', label: 'Voided' }, { value: 'all', label: 'All' }]} onchange={(v) => router.setQuery({ status: v === 'active' ? null : v })} /></div>
    {#if rangeErr}<p id="f-range-err" class="field-error w-full">{rangeErr}</p>{/if}
    {#if chips.length}
      <div class="flex w-full flex-wrap items-center gap-1.5 pt-1">
        {#each chips as ch (ch.label)}
          <button type="button" class="tag !py-1 hover:bg-border" aria-label="Remove filter: {ch.label}" onclick={ch.clear}>{ch.label}<X size={12} strokeWidth={1.8} aria-hidden="true" /></button>
        {/each}
        <button type="button" class="text-xs font-semibold text-accent hover:underline" onclick={clearAll}>Clear all</button>
      </div>
    {/if}
  </form>

  {#if fImport && qp.get('n')}
    <div class="banner banner-info flex flex-wrap items-center gap-2" role="status">
      <span>Imported <span class="num">{qp.get('n')}</span> transactions on {fmtDate(qp.get('on') ?? '')}.</span>
      <button type="button" class="font-semibold text-accent underline" onclick={() => (confirmUndo = true)}>Undo import</button>
    </div>
  {/if}

  {#if list.error}
    <ErrorCard what="the ledger" error={list.error} onretry={list.reload} overviewHref={cpath(cid)} />
  {:else}
    <section class="panel overflow-auto" aria-busy={list.loading || list.refreshing}>
      <table class="tbl {density.compact ? 'dense' : ''}" role="grid" aria-label="Ledger transactions" use:grid={{ onopen: (row) => router.navigate(cpath(cid, `/ledger/${row.dataset.id}`)) }}>
        <thead>
          <tr>
            <th scope="col" class="r w-14">Seq</th>
            <th scope="col">Date</th>
            <th scope="col">Type</th>
            <th scope="col">Stakeholder(s)</th>
            <th scope="col">Class</th>
            <th scope="col" class="r">Quantity</th>
            <th scope="col" class="r">Price / amount</th>
            <th scope="col">Status</th>
            <th scope="col"><span class="vh">Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {#if list.loading && !list.data}
            {#each Array.from({ length: 12 }, (_, i) => i) as i (i)}
              <tr><td><Skeleton w="60%" class="ml-auto" /></td><td><Skeleton w="70%" /></td><td><Skeleton w="{50 + (i % 3) * 15}%" /></td><td><Skeleton w="{40 + (i % 4) * 12}%" /></td><td><Skeleton w="50%" /></td><td><Skeleton w="60%" class="ml-auto" /></td><td><Skeleton w="50%" class="ml-auto" /></td><td><Skeleton w="40%" /></td><td></td></tr>
            {/each}
          {:else if rows.length === 0}
            <tr>
              <td colspan="9">
                {#if anyFilter}
                  <p class="py-10 text-center text-sm text-text-muted">No transactions match these filters. <button type="button" class="font-semibold text-accent hover:underline" onclick={clearAll}>Clear filters</button></p>
                {:else}
                  <EmptyState icon={List} title="The ledger is empty" body="Every share, option and SAFE starts as a dated transaction here.">
                    {#snippet actions()}
                      <Button variant="primary" icon={Plus} onclick={() => (picker = true)}>Add transaction</Button>
                      <Button icon={Upload} href={cpath(cid, '/ledger/import')}>Import CSV</Button>
                    {/snippet}
                  </EmptyState>
                {/if}
              </td>
            </tr>
          {:else}
            {#each rows as t (t.id)}
              {@const voided = t.status === 'voided'}
              <tr
                data-row
                data-id={t.id}
                tabindex="-1"
                class="clickable {voided ? 'voided' : ''} {flashId === t.id ? 'flash' : ''}"
                aria-selected={r.params.txid === t.id}
                onclick={(e) => !(e.target as HTMLElement).closest('button, a') && router.navigate(cpath(cid, `/ledger/${t.id}`))}
              >
                <td class="r text-text-muted">#{t.seq}</td>
                <td class="num text-xs"><span class="strike">{fmtDate(t.effectiveDate)}</span></td>
                <td><span class="strike font-medium">{txMeta(t.type).label}</span></td>
                <td class="max-w-[16rem] truncate"><span class="strike">{who(t)}</span></td>
                <td class="muted"><span class="strike">{cls(t)}</span></td>
                <td class="r {t.derived.quantityDelta < 0 ? 'delta-neg' : ''}"><span class="strike">{t.derived.quantityDelta ? fmtSharesSigned(t.derived.quantityDelta) : '—'}</span></td>
                <td class="r"><span class="strike">{price(t)}</span></td>
                <td>
                  {#if voided}<span class="tag tag-danger" title={t.voidReason ?? ''}>Voided</span>{:else if t.replacesTransactionId}<span class="tag tag-trace">Edited</span>{:else}<span class="tag tag-ok">Active</span>{/if}
                </td>
                <td class="relative w-10">
                  <button type="button" tabindex="-1" class="grid size-7 place-items-center rounded-sm text-text-muted hover:bg-surface-sunken" aria-label="Actions for #{t.seq}" aria-haspopup="menu" aria-expanded={menuFor === t.id} onclick={() => (menuFor = menuFor === t.id ? null : t.id)}>
                    <Ellipsis size={16} strokeWidth={1.6} />
                  </button>
                  {#if menuFor === t.id}
                    <div role="menu" tabindex="-1" class="absolute top-full right-2 z-30 w-36 rounded-md border border-border bg-surface-raised py-1 text-sm shadow-md" onfocusout={(e) => !(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node) && (menuFor = null)}>
                      <a role="menuitem" href={cpath(cid, `/ledger/${t.id}`)} class="block px-3 py-1.5 no-underline hover:bg-surface-hover" onclick={() => (menuFor = null)}>Open</a>
                      <a role="menuitem" href={cpath(cid, `/ledger/new?type=${t.type}&source=${t.id}`)} class="block px-3 py-1.5 no-underline hover:bg-surface-hover" onclick={() => (menuFor = null)}>Duplicate</a>
                      {#if !voided}<a role="menuitem" href={cpath(cid, `/ledger/${t.id}`)} class="block px-3 py-1.5 text-danger no-underline hover:bg-surface-hover" onclick={() => (menuFor = null)}>Void…</a>{/if}
                    </div>
                  {/if}
                </td>
              </tr>
            {/each}
          {/if}
        </tbody>
      </table>
      {#if cursor}
        <div class="border-t border-border p-3 text-center"><Button loading={loadingMore} loadingLabel="Loading…" onclick={loadMore}>Load more</Button></div>
      {/if}
    </section>
  {/if}
</div>

{#if drawerOpen && (!sourceId || source.data || source.error)}
  {#key r.params.txid ?? `new:${drawerType ?? ''}:${sourceId ?? ''}`}
    <TxDrawer
      {cid}
      txid={r.name === 'ledger-tx' ? r.params.txid : null}
      initialType={drawerType}
      {prefill}
      onclose={closeDrawer}
      ondone={(_seq, id) => {
        flashId = id;
        closeDrawer();
        setTimeout(() => (flashId = null), 1600);
      }}
    />
  {/key}
{/if}

{#if exporting}
  <Modal title="Export ledger CSV" onclose={() => (exporting = false)}>
    <fieldset class="mt-1 grid gap-2 text-text">
      <legend class="vh">Which transactions</legend>
      <label class="flex items-center gap-2 text-sm"><input type="radio" name="scope" value="all" bind:group={exportScope} class="accent-[var(--color-accent)]" />All transactions</label>
      <label class="flex items-center gap-2 text-sm"><input type="radio" name="scope" value="filtered" bind:group={exportScope} class="accent-[var(--color-accent)]" />Only filtered (<span class="num">{list.data?.total ?? rows.length}</span>)</label>
      <div class="mt-2"><Checkbox id="exp-voided" label="Include voided transactions" bind:checked={includeVoided} /></div>
    </fieldset>
    {#snippet actions()}
      <Button onclick={() => (exporting = false)}>Cancel</Button>
      <Button variant="primary" icon={Download} onclick={doExport}>Export CSV</Button>
    {/snippet}
  </Modal>
{/if}

{#if confirmUndo}
  <Modal title="Undo this import?" alert onclose={() => (confirmUndo = false)}>
    <p class="text-sm">Every transaction from this import is voided with the reason “Import undone”. Stakeholders and classes it created are kept.</p>
    {#snippet actions()}
      <Button onclick={() => (confirmUndo = false)}>Cancel</Button>
      <Button variant="danger" loading={undoing} onclick={undoImport}>Undo import</Button>
    {/snippet}
  </Modal>
{/if}
