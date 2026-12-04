<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api, unwrap, type ItemSort, type ItemSummary, type Schemas } from '../../lib/api/client';
  import { session, domainDot, domainName } from '../../lib/session.svelte';
  import { explain } from '../../lib/explain.svelte';
  import { f2, int, levelLabel } from '../../lib/format';
  import { pageKey } from '../../lib/ui.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Input from '../../lib/components/Input.svelte';
  import Select from '../../lib/components/Select.svelte';
  import Table, { type Column } from '../../lib/components/Table.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import ItemStatus from '../../lib/components/ItemStatus.svelte';
  import StatusChip from '../../lib/components/StatusChip.svelte';
  import StatTile from '../../lib/components/StatTile.svelte';
  import ItemEditor from './ItemEditor.svelte';

  const PAGE = 100;
  let q = $state('');
  let domainId = $state<string | number>('');
  let level = $state<string>('');
  let status = $state<string>('');
  let sort = $state('code');
  let offset = $state(0);

  let rows = $state<ItemSummary[]>([]);
  let total = $state(0);
  let loadState = $state<'loading' | 'error' | 'ready'>('loading');
  let selected = $state(-1);
  let table = $state<ReturnType<typeof Table<ItemSummary>> | null>(null);

  let stats = $state<Schemas['ItemStats'] | null>(null);
  let statsState = $state<'idle' | 'loading' | 'error' | 'ready'>('idle');
  let editorOpen = $state(false);
  let editorId = $state<number | null>(null);

  const filtered = $derived(q !== '' || domainId !== '' || level !== '' || status !== '');
  const current = $derived(selected >= 0 ? rows[selected] : undefined);

  let seq = 0;
  async function load() {
    const my = ++seq;
    loadState = 'loading';
    try {
      const r = await unwrap(
        api.GET('/api/items', {
          params: {
            query: {
              q: q || undefined,
              domain_id: domainId === '' ? undefined : Number(domainId),
              level: (level || undefined) as Schemas['CognitiveLevel'] | undefined,
              status: (status || undefined) as Schemas['ItemStatus'] | undefined,
              sort: sort as ItemSort,
              limit: PAGE,
              offset,
            },
          },
        }),
      );
      if (my !== seq) return;
      rows = r.items;
      total = r.total;
      loadState = 'ready';
      if (selected >= rows.length) selected = rows.length ? 0 : -1;
    } catch {
      if (my === seq) loadState = 'error';
    }
  }

  // Reload on filter change; search is debounced.
  let qTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void [domainId, level, status, sort, offset];
    untrack(() => void load());
  });
  function onSearch() {
    clearTimeout(qTimer);
    qTimer = setTimeout(() => {
      offset = 0;
      void load();
    }, 200);
  }
  onMount(() => {
    void session.loadBlueprint().catch(() => {});
  });

  let statsSeq = 0;
  $effect(() => {
    const it = current;
    if (!it) {
      stats = null;
      statsState = 'idle';
      return;
    }
    const my = ++statsSeq;
    statsState = 'loading';
    unwrap(api.GET('/api/items/{itemId}/stats', { params: { path: { itemId: it.id } } }))
      .then((s) => {
        if (my !== statsSeq) return;
        stats = s;
        statsState = 'ready';
      })
      .catch(() => {
        if (my === statsSeq) statsState = 'error';
      });
  });

  function clearFilters() {
    q = '';
    domainId = '';
    level = '';
    status = '';
    offset = 0;
    void load();
  }
  function onsort(key: string) {
    sort = sort === key ? '-' + key : key;
    offset = 0;
  }
  function openEditor(id: number | null) {
    editorId = id;
    editorOpen = true;
  }
  function onSaved(it: Schemas['Item']) {
    const i = rows.findIndex((r) => r.id === it.id);
    if (i >= 0) rows[i] = { ...rows[i], ...it };
    else void load();
    editorId = it.id;
  }

  function onKey(e: KeyboardEvent) {
    if (!pageKey(e) || editorOpen) return;
    if (e.key === 'j') {
      e.preventDefault();
      table?.move(1);
    } else if (e.key === 'k') {
      e.preventDefault();
      table?.move(-1);
    } else if (e.key === 'n') {
      e.preventDefault();
      openEditor(null);
    } else if (e.key === 'e' && stats) {
      if ((e.target as HTMLElement).closest('[data-stat-tile]')) return;
      e.preventDefault();
      explain.show(stats.p.trace, stats.p.estimated ?? false);
    } else if (e.key === 'Enter' && current && (e.target as HTMLElement) === document.body) {
      openEditor(current.id);
    }
  }

  const columns: Column[] = [
    { key: 'code', label: 'ID', sortable: true, width: '96px' },
    { key: 'stem', label: 'Stem' },
    { key: 'domain', label: 'Domain', width: '200px' },
    { key: 'level', label: 'Level', width: '110px' },
    { key: 'status', label: 'Status', width: '120px' },
    { key: 'p', label: 'p', align: 'right', sortable: true, width: '72px' },
    { key: 'r_pb', label: 'r_pb', align: 'right', sortable: true, width: '80px' },
    { key: 'exposure', label: 'Exposure', align: 'right', sortable: true, width: '100px' },
  ];
  const domainOptions = $derived((session.blueprint?.domains ?? []).map((d) => ({ value: d.id, label: d.name })));
  const levelOptions = $derived((session.blueprint?.levels ?? ['recall', 'application', 'analysis']).map((l) => ({ value: l, label: levelLabel(l) })));
  const statusOptions = [
    { value: 'draft', label: 'Draft' },
    { value: 'in_review', label: 'In review' },
    { value: 'approved', label: 'Approved' },
    { value: 'retired', label: 'Retired' },
  ];
</script>

<svelte:window onkeydown={onKey} />

<div class="flex h-full flex-col">
  <div class="flex flex-wrap items-center gap-3 border-b border-border bg-surface px-6 py-3" role="search" aria-label="Filter items">
    <div class="mr-2 flex flex-col">
      <h1 class="font-display text-xl font-semibold text-fg">Items</h1>
      <span class="text-xs text-fg-muted" aria-live="polite">{loadState === 'ready' ? `${int(total)} item${total === 1 ? '' : 's'}` : ' '}</span>
    </div>
    <Input
      label="Search items"
      hideLabel
      class="w-72"
      placeholder="Search stems or IDs"
      icon="search"
      kbdHint="/"
      data-search
      bind:value={q}
      oninput={onSearch}
      onkeydown={(e: KeyboardEvent) => {
        if (e.key === 'Escape') (e.currentTarget as HTMLElement).blur();
        if (e.key === 'Enter') {
          (e.currentTarget as HTMLElement).blur();
          table?.select(0);
        }
      }}
    />
    <Select label="Domain" hideLabel class="w-52" options={domainOptions} placeholder="All domains" bind:value={domainId} onchange={() => (offset = 0)} />
    <Select label="Level" hideLabel class="w-36" options={levelOptions} placeholder="All levels" bind:value={level} onchange={() => (offset = 0)} />
    <Select label="Status" hideLabel class="w-36" options={statusOptions} placeholder="All statuses" bind:value={status} onchange={() => (offset = 0)} />
    {#if filtered}<Button variant="ghost" onclick={clearFilters}>Clear filters</Button>{/if}
    <Button variant="primary" icon="plus" class="ml-auto" onclick={() => openEditor(null)} aria-keyshortcuts="n">New item</Button>
  </div>

  <!-- stats strip for the selected item -->
  <section class="flex h-[120px] shrink-0 items-stretch gap-3 overflow-hidden border-b border-border bg-bg px-6 py-3" aria-label="Selected item statistics">
    {#if !current}
      <p class="self-center text-sm text-fg-muted">Select an item with <kbd class="font-mono">j</kbd>/<kbd class="font-mono">k</kbd> or a click to see its statistics.</p>
    {:else}
      <div class="flex w-56 flex-col justify-center">
        <span class="num text-sm font-semibold text-fg">{current.code}</span>
        <span class="line-clamp-2-safe text-xs text-fg-muted">{current.stem_preview}</span>
      </div>
      {#if statsState === 'error'}
        <p class="self-center text-sm text-danger-fg" role="alert">Could not load statistics for {current.code}.</p>
      {:else}
        <StatTile class="w-40" size="md" label="p-value" stat={stats?.p} loading={statsState === 'loading'} />
        <StatTile class="w-40" size="md" label="Point-biserial" stat={stats?.r_pb} loading={statsState === 'loading'} />
        <StatTile class="w-36" size="md" label="Responses" text={int(stats?.n)} loading={statsState === 'loading'} />
        <StatTile
          class="w-40"
          size="md"
          label="Exposure"
          text={int(stats?.exposure)}
          sub={stats?.over_exposed ? 'over-exposed' : 'attempts that saw it'}
          loading={statsState === 'loading'}
        />
        {#if stats && stats.by_form.length}
          <div class="flex min-w-0 flex-1 flex-col justify-center overflow-x-auto">
            <table class="w-full max-w-sm text-xs">
              <caption class="caps text-left">By form</caption>
              <thead><tr class="text-fg-muted"><th scope="col" class="pr-4 text-left font-medium">Form</th><th scope="col" class="pr-4 text-right font-medium">n</th><th scope="col" class="pr-4 text-right font-medium">p</th><th scope="col" class="text-right font-medium">r_pb</th></tr></thead>
              <tbody>
                {#each stats.by_form as f (f.form_id)}
                  <tr><td class="pr-4 text-fg">{f.form_name}</td><td class="num pr-4 text-right">{int(f.n)}</td><td class="num pr-4 text-right">{f2(f.p)}</td><td class="num text-right">{f2(f.r_pb)}</td></tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      {/if}
    {/if}
  </section>

  <div class="min-h-0 flex-1 overflow-auto bg-surface">
    <Table
      bind:this={table}
      label="Item bank"
      testid="items-table"
      {rows}
      {columns}
      rowKey={(r) => r.id}
      bind:selected
      rowcount={total}
      status={loadState}
      {sort}
      {onsort}
      onopen={(r) => openEditor(r.id)}
    >
      {#snippet cell(r, c)}
        {#if c.key === 'code'}<span class="num font-medium text-fg">{r.code}</span>
        {:else if c.key === 'stem'}<span class="block max-w-[44vw] truncate text-fg">{r.stem_preview}</span>
        {:else if c.key === 'domain'}<span class="flex items-center gap-2 text-fg-muted"
            ><span class="size-2 rounded-xs {domainDot(session.domain(r.domain_id)?.position)}"></span><span class="truncate">{domainName(r.domain_id)}</span></span
          >
        {:else if c.key === 'level'}<span class="text-fg-muted">{levelLabel(r.level)}</span>
        {:else if c.key === 'status'}<ItemStatus status={r.status} />
        {:else if c.key === 'p'}<span class="num {r.stats_estimated ? 'text-fg-subtle italic' : 'text-fg'}" title={r.stats_estimated ? 'estimated (domain prior)' : undefined}>{f2(r.p)}</span>
        {:else if c.key === 'r_pb'}<span class="num {r.stats_estimated ? 'text-fg-subtle italic' : 'text-fg'}">{f2(r.r_pb)}</span>
        {:else if c.key === 'exposure'}<span class="inline-flex items-center justify-end gap-1.5"
            >{#if r.over_exposed}<StatusChip tone="warning" icon="warn" label="over-exposed">over</StatusChip>{/if}<span class="num text-fg">{int(r.exposure)}</span></span
          >
        {/if}
      {/snippet}
      {#snippet empty()}
        {#if filtered}
          <EmptyState compact title="No items match these filters" body="Try removing a filter or searching by item ID.">
            {#snippet action()}<Button onclick={clearFilters}>Clear filters</Button>{/snippet}
          </EmptyState>
        {:else}
          <EmptyState compact title="Your bank is empty" body="Write the first item, or run the seed script to load the demo bank.">
            {#snippet action()}<Button variant="primary" icon="plus" onclick={() => openEditor(null)}>New item</Button>{/snippet}
          </EmptyState>
        {/if}
      {/snippet}
      {#snippet error()}
        <EmptyState compact tone="error" title="Could not load items" body="The server returned an error. Check that the API is running, then retry.">
          {#snippet action()}<Button onclick={load}>Retry</Button>{/snippet}
        </EmptyState>
      {/snippet}
    </Table>
    {#if loadState === 'ready' && total > PAGE}
      <div class="flex items-center justify-end gap-2 border-t border-border px-6 py-2 text-sm text-fg-muted">
        <span class="num">{offset + 1}–{Math.min(offset + PAGE, total)} of {total}</span>
        <Button size="sm" icon="chevronLeft" disabled={offset === 0} onclick={() => (offset = Math.max(0, offset - PAGE))}>Previous</Button>
        <Button size="sm" disabled={offset + PAGE >= total} onclick={() => (offset += PAGE)}>Next</Button>
      </div>
    {/if}
  </div>
</div>

<ItemEditor bind:open={editorOpen} itemId={editorId} onsaved={onSaved} />
