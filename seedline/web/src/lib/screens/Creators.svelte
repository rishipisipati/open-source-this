<script lang="ts">
  import { untrack } from 'svelte';
  import { api, call, type CreatorRow, type Product, type Stage, type Tier } from '../api/client';
  import Button from '../components/Button.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Input from '../components/Input.svelte';
  import MultiSelect from '../components/MultiSelect.svelte';
  import Table, { type Column } from '../components/Table.svelte';
  import Skeleton from '../components/Skeleton.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import ErrorState from '../components/ErrorState.svelte';
  import StagePill from '../components/StagePill.svelte';
  import { useKeys } from '../stores/keys.svelte';
  import { ui, openCreator } from '../stores/ui.svelte';
  import { bps, count, money, date, humanize, initials } from '../format';

  type SortKey = 'handle' | 'tier' | 'stage' | 'followers' | 'posting_rate_bps' | 'gmv_30d_cents' | 'cost_cents' | 'roi_bps' | 'last_activity_at';
  const TIERS: Tier[] = ['nano', 'micro', 'mid', 'macro'];
  const STAGES: Stage[] = ['prospect', 'invited', 'accepted', 'sample_requested', 'sample_approved', 'shipped', 'posted', 'selling', 'declined', 'rejected', 'ghosted'];
  const PAGE_SIZE = 50;

  let rows = $state<CreatorRow[]>([]);
  let total = $state(0);
  let page = $state(1);
  let loading = $state(true);
  let error = $state<unknown>(null);
  let products = $state<Product[]>([]);

  let tiers = $state<Tier[]>([]);
  let stages = $state<Stage[]>([]);
  let categories = $state<string[]>([]);
  let roiMin = $state('');
  let roiMax = $state('');
  let q = $state('');
  let qDebounced = $state('');
  let sort = $state<SortKey>('roi_bps');
  let order = $state<'asc' | 'desc'>('desc');
  let focused = $state(0);
  let table: Table<CreatorRow> | null = $state(null);
  let searchEl: HTMLInputElement | null = $state(null);

  const categoryOptions = $derived([...new Set(products.map((p) => p.category))].sort().map((c) => ({ value: c, label: c })));
  const toBps = (s: string): number | undefined => {
    const n = Number(s.replace(/x$/i, '').trim());
    return s.trim() === '' || !Number.isFinite(n) || n < 0 ? undefined : Math.round(n * 10000);
  };
  const roiMinErr = $derived(roiMin.trim() !== '' && toBps(roiMin) === undefined ? 'Enter a number like 1.5' : null);
  const roiMaxErr = $derived(roiMax.trim() !== '' && toBps(roiMax) === undefined ? 'Enter a number like 3' : null);
  const filtered = $derived(tiers.length + stages.length + categories.length > 0 || !!roiMin.trim() || !!roiMax.trim() || !!qDebounced.trim());

  (async () => {
    try {
      products = (await call(api.GET('/api/v1/products'))).items;
    } catch {
      /* category filter stays empty */
    }
  })();

  async function load() {
    loading = true;
    error = null;
    try {
      const r = await call(
        api.GET('/api/v1/creators', {
          params: {
            query: {
              tier: tiers.length ? tiers : undefined,
              stage: stages.length ? stages : undefined,
              category: categories.length ? categories : undefined,
              roi_min_bps: toBps(roiMin),
              roi_max_bps: toBps(roiMax),
              q: qDebounced.trim() || undefined,
              sort,
              order,
              page,
              page_size: PAGE_SIZE,
            },
          },
        }),
      );
      rows = r.items;
      total = r.total;
      focused = Math.min(focused, Math.max(0, rows.length - 1));
    } catch (e) {
      error = e;
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    const t = setTimeout(() => (qDebounced = q), 200);
    return () => clearTimeout(t);
  });
  $effect(() => {
    void [tiers, stages, categories, roiMin, roiMax, qDebounced, sort, order, page];
    if (roiMinErr || roiMaxErr) return;
    untrack(load);
  });
  function resetPage() {
    page = 1;
  }

  function onsort(key: string) {
    if (sort === key) order = order === 'asc' ? 'desc' : 'asc';
    else {
      sort = key as SortKey;
      order = key === 'handle' || key === 'tier' || key === 'stage' ? 'asc' : 'desc';
    }
    page = 1;
  }
  function clearFilters() {
    tiers = [];
    stages = [];
    categories = [];
    roiMin = '';
    roiMax = '';
    q = '';
    page = 1;
  }
  function open(i: number) {
    const r = rows[i];
    if (r) openCreator(r.id, rows.map((x) => x.id));
  }
  function move(d: number) {
    if (!rows.length) return;
    focused = Math.max(0, Math.min(rows.length - 1, focused + d));
    table?.focusRow(focused);
    if (ui.creatorId !== null) open(focused);
  }

  useKeys(() => ({
    j: () => move(1),
    arrowdown: () => move(1),
    k: () => move(-1),
    arrowup: () => move(-1),
    enter: () => open(focused),
    '/': () => searchEl?.focus(),
  }));

  const columns: Column[] = [
    { key: 'handle', label: 'Creator', sortable: true },
    { key: 'tier', label: 'Tier', sortable: true, width: '5.5rem' },
    { key: 'stage', label: 'Stage', sortable: true, width: '10rem' },
    { key: 'followers', label: 'Followers', align: 'right', sortable: true, width: '7rem' },
    { key: 'posting_rate_bps', label: 'Posting', align: 'right', sortable: true, width: '6rem' },
    { key: 'gmv_30d_cents', label: 'GMV 30d', align: 'right', sortable: true, width: '7rem' },
    { key: 'cost_cents', label: 'Cost', align: 'right', sortable: true, width: '6.5rem' },
    { key: 'roi_bps', label: 'ROI', align: 'right', sortable: true, width: '5.5rem' },
    { key: 'last_activity_at', label: 'Last activity', align: 'right', sortable: true, width: '7.5rem' },
  ];
  const pages = $derived(Math.max(1, Math.ceil(total / PAGE_SIZE)));
</script>

<PageHeader title="Creators" sub={loading ? undefined : `${count(total)} ${filtered ? 'match' : 'total'}`} />

<div class="flex shrink-0 flex-wrap items-start gap-2 border-b border-border px-6 py-2">
  <div class="w-56"><Input label="Search creators" hideLabel type="search" placeholder="Search handle or name  /" bind:value={q} bind:el={searchEl} oninput={resetPage} /></div>
  <MultiSelect label="Tier" bind:values={tiers} options={TIERS.map((t) => ({ value: t, label: t }))} onchange={resetPage} />
  <MultiSelect label="Stage" bind:values={stages} options={STAGES.map((s) => ({ value: s, label: humanize(s) }))} onchange={resetPage} />
  <MultiSelect label="Category" bind:values={categories} options={categoryOptions} onchange={resetPage} />
  <div class="w-24"><Input label="Minimum ROI" hideLabel numeric unit="x" placeholder="ROI min" bind:value={roiMin} error={roiMinErr} oninput={resetPage} /></div>
  <div class="w-24"><Input label="Maximum ROI" hideLabel numeric unit="x" placeholder="ROI max" bind:value={roiMax} error={roiMaxErr} oninput={resetPage} /></div>
  {#if filtered}<Button variant="ghost" onclick={clearFilters}>Clear filters</Button>{/if}
</div>

<div class="min-h-0 flex-1 overflow-y-auto" aria-busy={loading}>
  {#if loading && !rows.length}
    <div class="flex flex-col">{#each Array(10) as _, i (i)}<div class="flex h-(--layout-row) items-center gap-4 border-b border-border px-3"><Skeleton class="size-6 rounded-full" /><Skeleton class="h-3.5 w-40" /><Skeleton class="h-3.5 w-20" /><Skeleton class="ml-auto h-3.5 w-24" /></div>{/each}</div>
  {:else if error}
    <ErrorState message="Couldn't load creators. Retry" {error} onretry={load} />
  {:else if !rows.length}
    {#if filtered}
      <EmptyState title="No creators match these filters. Clear filters"><Button onclick={clearFilters}>Clear filters</Button></EmptyState>
    {:else}
      <EmptyState title="No creators yet. Advance the simulator to bring in creators." />
    {/if}
  {:else}
    <div class="transition-opacity {loading ? 'opacity-60' : ''}">
      <Table bind:this={table} label="Creators" grid {columns} {rows} rowKey={(r: CreatorRow) => r.id} bind:focused {sort} {order} {onsort}
        selectedKeys={ui.creatorId !== null ? [ui.creatorId] : []}
        rowLabel={(r: CreatorRow) => `${r.display_name}, @${r.handle}, ${r.tier}, ${humanize(r.stage)}, ROI ${bps(r.roi_bps, 'roi')}`}
        onrowclick={(_r: CreatorRow, i: number) => open(i)}>
        {#snippet cell(r: CreatorRow, c: Column)}
          {#if c.key === 'handle'}
            <span class="flex items-center gap-2">
              <span class="grid size-6 shrink-0 place-items-center rounded-full bg-surface-sunken text-2xs font-semibold text-fg-muted" aria-hidden="true">{initials(r.display_name)}</span>
              <span class="num">@{r.handle}</span><span class="truncate text-xs text-fg-muted">{r.display_name}</span>
            </span>
          {:else if c.key === 'tier'}<span class="text-fg-muted">{r.tier}</span>
          {:else if c.key === 'stage'}<StagePill stage={r.stage} />
          {:else if c.key === 'followers'}{count(r.followers)}
          {:else if c.key === 'posting_rate_bps'}{bps(r.posting_rate_bps)}
          {:else if c.key === 'gmv_30d_cents'}{money(r.gmv_30d_cents)}
          {:else if c.key === 'cost_cents'}{money(r.cost_cents)}
          {:else if c.key === 'roi_bps'}<span class={r.roi_bps === null ? 'text-fg-muted' : r.roi_bps < 10000 ? 'text-danger-fg' : 'text-success-fg'}>{bps(r.roi_bps, 'roi')}</span>
          {:else}<span class="text-xs text-fg-muted">{date(r.last_activity_at)}</span>
          {/if}
        {/snippet}
      </Table>
    </div>
    <div class="flex items-center justify-end gap-3 px-6 py-2 text-xs text-fg-muted">
      <span class="num">{count((page - 1) * PAGE_SIZE + 1)}–{count(Math.min(total, page * PAGE_SIZE))} of {count(total)}</span>
      <Button size="sm" variant="secondary" disabled={page <= 1} onclick={() => (page = Math.max(1, page - 1))}>Previous</Button>
      <Button size="sm" variant="secondary" disabled={page >= pages} onclick={() => (page = Math.min(pages, page + 1))}>Next</Button>
    </div>
  {/if}
</div>
