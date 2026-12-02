<script lang="ts">
  import { untrack } from 'svelte';
  import { api, call, ApiError, type SampleRequest, type Explanation, type Tier, type RuleAction, type Product } from '../api/client';
  import Button from '../components/Button.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Input from '../components/Input.svelte';
  import Select from '../components/Select.svelte';
  import Table, { type Column } from '../components/Table.svelte';
  import Skeleton from '../components/Skeleton.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import ErrorState from '../components/ErrorState.svelte';
  import VerdictPill from '../components/VerdictPill.svelte';
  import Evidence from '../components/Evidence.svelte';
  import Kbd from '../components/Kbd.svelte';
  import { useKeys } from '../stores/keys.svelte';
  import { toast } from '../stores/toast.svelte';
  import { refreshMe } from '../stores/session.svelte';
  import { openCreator } from '../stores/ui.svelte';
  import { ACTION_LABEL } from '../rules/fields';
  import { bps, count, money, dateTime, plural } from '../format';

  let items = $state<SampleRequest[]>([]);
  let total = $state(0);
  let nextCursor = $state<string | null>(null);
  let loading = $state(true);
  let loadingMore = $state(false);
  let error = $state<unknown>(null);
  let products = $state<Product[]>([]);

  let tier = $state<Tier | ''>('');
  let category = $state('');
  let verdict = $state<RuleAction | ''>('');
  let q = $state('');
  let qDebounced = $state('');

  let focused = $state(0);
  let selected = $state<number[]>([]);
  let anchor = $state<number | null>(null);
  let explain = $state<Explanation | null>(null);
  let explainOpen = $state(false);
  let explainLoading = $state(false);
  let busy = $state(false);
  let lastUndo = $state<{ ids: number[]; label: string } | null>(null);

  let table: Table<SampleRequest> | null = $state(null);
  let searchEl: HTMLInputElement | null = $state(null);

  const current = $derived(items[focused] ?? null);
  const categories = $derived([...new Set(products.map((p) => p.category))].sort());

  async function loadProducts() {
    try {
      products = (await call(api.GET('/api/v1/products'))).items;
    } catch {
      /* filters fall back to no categories */
    }
  }
  loadProducts();

  function query(cursor?: string) {
    return {
      status: 'pending' as const,
      tier: tier || undefined,
      category: category || undefined,
      verdict: verdict || undefined,
      q: qDebounced.trim() || undefined,
      cursor,
      limit: 50,
    };
  }

  async function load() {
    loading = true;
    error = null;
    try {
      const r = await call(api.GET('/api/v1/requests', { params: { query: query() } }));
      items = r.items;
      total = r.total;
      nextCursor = r.next_cursor;
      focused = Math.min(focused, Math.max(0, items.length - 1));
      selected = selected.filter((id) => items.some((i) => i.id === id));
    } catch (e) {
      error = e;
    } finally {
      loading = false;
    }
  }
  async function loadMore() {
    if (!nextCursor || loadingMore) return;
    loadingMore = true;
    try {
      const r = await call(api.GET('/api/v1/requests', { params: { query: query(nextCursor) } }));
      const seen = new Set(items.map((i) => i.id));
      items = [...items, ...r.items.filter((i) => !seen.has(i.id))];
      nextCursor = r.next_cursor;
    } catch (e) {
      toast(`Couldn't load more requests. ${e instanceof Error ? e.message : ''}`, 'error');
    } finally {
      loadingMore = false;
    }
  }

  $effect(() => {
    const t = setTimeout(() => (qDebounced = q), 200);
    return () => clearTimeout(t);
  });
  $effect(() => {
    void [tier, category, verdict, qDebounced];
    untrack(load);
  });

  $effect(() => {
    // Collapse the full explanation when the focused request changes.
    void current?.id;
    untrack(() => {
      explainOpen = false;
      explain = null;
    });
  });

  function rowLabel(r: SampleRequest): string {
    return `${r.creator.display_name}, @${r.creator.handle}, ${r.product.name}, rule would ${ACTION_LABEL[r.verdict.action].toLowerCase()}`;
  }

  function move(delta: number) {
    if (!items.length) return;
    focused = Math.max(0, Math.min(items.length - 1, focused + delta));
    table?.focusRow(focused);
    if (focused >= items.length - 5 && nextCursor) loadMore();
  }

  async function decide(ids: number[], decision: 'approve' | 'reject') {
    if (busy || !ids.length) return;
    busy = true;
    const verb = decision === 'approve' ? 'Approved' : 'Rejected';
    try {
      let done: number[];
      if (ids.length === 1) {
        await call(api.POST('/api/v1/requests/{id}/decision', { params: { path: { id: ids[0]! } }, body: { decision } }));
        done = ids;
      } else {
        const r = await call(api.POST('/api/v1/requests/bulk-decision', { body: { ids, decision } }));
        done = r.results.filter((x) => x.ok).map((x) => x.id);
        const failed = r.results.filter((x) => !x.ok);
        if (failed.length) toast(`${plural(failed.length, 'request')} couldn't be ${verb.toLowerCase()}: ${failed[0]?.error ?? 'conflict'}.`, 'warn');
      }
      const one = ids.length === 1 ? items.find((i) => i.id === ids[0]) : undefined;
      items = items.filter((i) => !done.includes(i.id));
      total = Math.max(0, total - done.length);
      selected = selected.filter((id) => !done.includes(id));
      focused = Math.min(focused, Math.max(0, items.length - 1));
      const label = one ? `${verb} @${one.creator.handle}, ${one.product.name}.` : `${verb} ${plural(done.length, 'request')}.`;
      lastUndo = { ids: done, label };
      if (done.length) toast(label, 'success', { label: 'Undo', run: () => void undo() });
      queueMicrotask(() => table?.focusRow(focused));
      refreshMe();
    } catch (e) {
      const msg = e instanceof ApiError && e.status === 409 ? e.message : `Couldn't save the decision. ${e instanceof Error ? e.message : ''}`;
      toast(msg, 'error');
    } finally {
      busy = false;
    }
  }

  async function undo() {
    const u = lastUndo;
    if (!u || !u.ids.length) return;
    lastUndo = null;
    try {
      if (u.ids.length === 1) {
        await call(api.POST('/api/v1/requests/{id}/decision', { params: { path: { id: u.ids[0]! } }, body: { decision: 'revert' } }));
      } else {
        await call(api.POST('/api/v1/requests/bulk-decision', { body: { ids: u.ids, decision: 'revert' } }));
      }
      toast(`Undone. ${plural(u.ids.length, 'request')} back in the inbox.`, 'info');
      await load();
      refreshMe();
    } catch (e) {
      toast(`Couldn't undo. ${e instanceof Error ? e.message : ''}`, 'error');
    }
  }

  function toggleSelect(id: number) {
    selected = selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id];
    anchor = items.findIndex((i) => i.id === id);
  }
  function selectRange() {
    if (!current) return;
    const from = anchor ?? focused;
    const [a, b] = from < focused ? [from, focused] : [focused, from];
    const ids = items.slice(a, b + 1).map((i) => i.id);
    selected = [...new Set([...selected, ...ids])];
  }
  function toggleAll() {
    selected = selected.length === items.length ? [] : items.map((i) => i.id);
  }

  async function toggleExplain() {
    if (!current) return;
    explainOpen = !explainOpen;
    if (explainOpen && (!explain || explain.request_id !== current.id)) {
      explainLoading = true;
      try {
        explain = await call(api.GET('/api/v1/requests/{id}/explanation', { params: { path: { id: current.id } } }));
      } catch (e) {
        toast(`Couldn't load the explanation. ${e instanceof Error ? e.message : ''}`, 'error');
        explainOpen = false;
      } finally {
        explainLoading = false;
      }
    }
  }

  const targetIds = () => (selected.length ? selected : current ? [current.id] : []);

  useKeys(() => ({
    j: () => move(1),
    arrowdown: () => move(1),
    k: () => move(-1),
    arrowup: () => move(-1),
    a: () => void decide(targetIds(), 'approve'),
    r: () => void decide(targetIds(), 'reject'),
    x: () => {
      if (current) toggleSelect(current.id);
    },
    'shift+x': () => selectRange(),
    e: () => void toggleExplain(),
    u: () => void undo(),
    enter: () => {
      if (current) openCreator(current.creator.id, items.map((i) => i.creator.id));
    },
    '/': () => searchEl?.focus(),
    escape: () => {
      if (document.activeElement === searchEl) searchEl?.blur();
      else if (selected.length) selected = [];
      else return false;
    },
  }));

  const columns: Column[] = [
    { key: 'sel', label: 'Select', width: '2.5rem', srOnly: true },
    { key: 'creator', label: 'Creator' },
    { key: 'product', label: 'Product' },
    { key: 'requested', label: 'Requested', width: '9rem' },
    { key: 'verdict', label: 'Verdict', width: '9rem' },
    { key: 'roi', label: 'Est. ROI', align: 'right', width: '6rem' },
  ];
</script>

<PageHeader title="Requests" sub={loading ? undefined : `${count(total)} pending`}>
  {#snippet actions()}
    <span class="flex items-center gap-3 text-xs text-fg-muted">
      <span><Kbd keys={['j', 'k']} /> move</span><span><Kbd keys="a" /> approve</span><span><Kbd keys="r" /> reject</span><span><Kbd keys="x" /> select</span><span><Kbd keys="u" /> undo</span>
    </span>
  {/snippet}
</PageHeader>

<div class="flex min-h-11 shrink-0 flex-wrap items-center gap-2 border-b border-border px-6 py-2">
  {#if selected.length}
    <div class="flex items-center gap-2" role="toolbar" aria-label="Bulk actions">
      <span class="num text-sm">{selected.length} selected</span>
      <Button variant="primary" size="sm" loading={busy} onclick={() => decide(selected, 'approve')}>Approve {selected.length}</Button>
      <Button variant="secondary" size="sm" disabled={busy} onclick={() => decide(selected, 'reject')}>Reject {selected.length}</Button>
      <Button variant="ghost" size="sm" onclick={() => (selected = [])}>Clear</Button>
    </div>
  {:else}
    <div class="w-60"><Input label="Search requests" hideLabel placeholder="Search creator or product  /" type="search" bind:value={q} bind:el={searchEl} /></div>
    <Select label="Tier" hideLabel bind:value={tier} class="w-32" options={[{ value: '', label: 'All tiers' }, ...(['nano', 'micro', 'mid', 'macro'] as const).map((t) => ({ value: t, label: t }))]} />
    <Select label="Category" hideLabel bind:value={category} class="w-40" options={[{ value: '', label: 'All categories' }, ...categories.map((c) => ({ value: c, label: c }))]} />
    <Select label="Verdict" hideLabel bind:value={verdict} class="w-40" options={[{ value: '', label: 'All verdicts' }, { value: 'auto_approve', label: 'Auto-approve' }, { value: 'send_to_review', label: 'Send to review' }, { value: 'auto_reject', label: 'Auto-reject' }]} />
  {/if}
</div>

<div class="flex min-h-0 flex-1">
  <div class="min-w-0 flex-1 overflow-y-auto" aria-busy={loading}>
    {#if loading && !items.length}
      <div class="flex flex-col">{#each Array(8) as _, i (i)}<div class="flex h-(--layout-row) items-center gap-4 border-b border-border px-3"><Skeleton class="h-3.5 w-4" /><Skeleton class="h-3.5 w-40" /><Skeleton class="h-3.5 w-48" /><Skeleton class="ml-auto h-3.5 w-16" /></div>{/each}</div>
    {:else if error}
      <ErrorState message="Couldn't load requests. Retry" {error} onretry={load} />
    {:else if !items.length}
      <EmptyState title="Inbox zero. No requests are waiting. New ones arrive as the simulator advances." />
    {:else}
      <Table bind:this={table} label="Pending sample requests" grid {columns} rows={items} rowKey={(r: SampleRequest) => r.id} bind:focused selectedKeys={selected} {rowLabel}>
        {#snippet cell(r: SampleRequest, c: Column)}
          {#if c.key === 'sel'}
            <input type="checkbox" class="size-3.5 accent-(--color-accent)" aria-label="Select request from @{r.creator.handle}" checked={selected.includes(r.id)}
              onclick={(e) => e.stopPropagation()} onchange={() => toggleSelect(r.id)} tabindex="-1" />
          {:else if c.key === 'creator'}
            <span class="num">@{r.creator.handle}</span> <span class="text-xs text-fg-muted">{r.creator.tier}</span>
          {:else if c.key === 'product'}<span class="text-fg-muted">{r.product.name}</span>
          {:else if c.key === 'requested'}<span class="num text-xs text-fg-muted">{dateTime(r.requested_at)}</span>
          {:else if c.key === 'verdict'}<VerdictPill action={r.verdict.action} />
          {:else}{bps(r.snapshot.est_roi_bps, 'roi')}
          {/if}
        {/snippet}
      </Table>
      <div class="flex items-center justify-between px-3 py-2 text-xs text-fg-muted">
        <label class="flex items-center gap-2"><input type="checkbox" class="accent-(--color-accent)" checked={selected.length === items.length && items.length > 0} onchange={toggleAll} /> Select all loaded</label>
        <span class="num">{items.length} of {total} loaded</span>
        {#if nextCursor}<Button size="sm" variant="ghost" loading={loadingMore} onclick={loadMore}>Load more</Button>{/if}
      </div>
    {/if}
  </div>

  <aside aria-label="Request detail" class="w-(--layout-replay) shrink-0 overflow-y-auto border-l border-border bg-surface">
    {#if current}
      {@const s = current.snapshot}
      <div class="flex flex-col gap-4 p-5">
        <div>
          <div class="flex items-center gap-2">
            <h2 class="num text-base font-semibold">@{current.creator.handle}</h2>
            <span class="text-xs text-fg-muted">{current.creator.tier}</span>
          </div>
          <p class="text-sm text-fg-muted">{current.creator.display_name} · {current.product.name}</p>
        </div>
        <dl class="grid grid-cols-2 gap-x-4 gap-y-2 rounded-md border border-border p-3 text-sm">
          <div><dt class="label">Followers</dt><dd class="num">{count(s.followers)}</dd></div>
          <div><dt class="label">Avg views</dt><dd class="num">{count(s.avg_views)}</dd></div>
          <div><dt class="label">GMV 30d</dt><dd class="num">{money(s.gmv_30d_cents)}</dd></div>
          <div><dt class="label">Posting rate</dt><dd class="num">{bps(s.posting_rate_bps)}</dd></div>
          <div><dt class="label">Open samples</dt><dd class="num">{count(s.open_samples)}</dd></div>
          <div><dt class="label">Est. ROI</dt><dd class="num">{bps(s.est_roi_bps, 'roi')}</dd></div>
        </dl>
        <p class="num text-sm text-fg-muted">COGS {money(current.cogs_cents, 'unit')} + ship {money(current.shipping_cents, 'unit')} = <span class="text-fg">{money(current.cogs_cents + current.shipping_cents, 'unit')}</span></p>
        <section aria-labelledby="trace-h">
          <div class="mb-2 flex items-center gap-2">
            <h3 id="trace-h" class="label">Verdict trace</h3>
            <VerdictPill action={current.verdict.action} />
          </div>
          <p class="mb-2 text-xs text-fg-muted">
            {#if current.verdict.matched_rule_name}Matched <span class="text-fg">{current.verdict.matched_rule_name}</span>{:else}No rule matched, fallthrough{/if}
            {#if current.verdict.rule_set_version}<span class="num"> · v{current.verdict.rule_set_version}</span>{/if}
          </p>
          {#if current.verdict.conditions.length}<Evidence conditions={current.verdict.conditions} />{/if}
          <button type="button" class="mt-2 flex h-7 items-center gap-1.5 text-xs text-fg-muted hover:text-fg" aria-expanded={explainOpen} onclick={toggleExplain}>
            <Kbd keys="e" /> {explainOpen ? 'Hide' : 'Show'} every rule
          </button>
          {#if explainOpen}
            {#if explainLoading}<Skeleton class="h-24" />{:else if explain}
              <ol class="mt-2 flex flex-col gap-2">
                {#each explain.rules as rr, i (rr.rule_id)}
                  <li class="rounded-md border border-border p-2.5 {rr.status === 'skipped' ? 'opacity-60' : ''}">
                    <div class="mb-1.5 flex items-center gap-2 text-sm"><span class="num text-xs text-fg-muted">{i + 1}</span><span class="font-[550]">{rr.name}</span>
                      <span class="ml-auto text-xs text-fg-muted">{rr.status === 'matched' ? 'Matched' : rr.status === 'skipped' ? 'Skipped' : 'Not matched'}</span></div>
                    {#if rr.conditions.length}<Evidence conditions={rr.conditions} />{/if}
                  </li>
                {/each}
              </ol>
            {/if}
          {/if}
        </section>
        <div class="flex gap-2 border-t border-border pt-4">
          <Button variant="primary" kbd="a" loading={busy} onclick={() => current && decide([current.id], 'approve')}>Approve</Button>
          <Button variant="secondary" kbd="r" disabled={busy} onclick={() => current && decide([current.id], 'reject')}>Reject</Button>
          <Button variant="ghost" onclick={() => current && openCreator(current.creator.id, items.map((i) => i.creator.id))}>Creator <Kbd keys="↵" /></Button>
        </div>
      </div>
    {:else if !loading}
      <p class="p-5 text-sm text-fg-muted">Select a request to see its evidence.</p>
    {/if}
  </aside>
</div>
