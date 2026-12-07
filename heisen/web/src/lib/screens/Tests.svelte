<script lang="ts" module>
  // Filters survive navigation to Test detail and back.
  const persisted = $state({
    q: '',
    status: [] as string[],
    suite: [] as string[],
    owner: [] as string[],
    sort: 'worst' as 'worst' | 'name' | 'flip_rate' | 'last_flip',
    focus: 0,
  });
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import { api, unwrap, type S } from '../api/client';
  import { session } from '../state/session.svelte';
  import { router } from '../state/router.svelte';
  import { ui } from '../state/ui.svelte';
  import { onKeys } from '../state/keys.svelte';
  import { num, relative, sha7 } from '../format';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import QuarantineBadge from '../ui/QuarantineBadge.svelte';
  import WilsonCI from '../ui/WilsonCI.svelte';
  import Avatar from '../ui/Avatar.svelte';
  import FacetMenu from '../ui/FacetMenu.svelte';
  import Drawer from '../ui/Drawer.svelte';
  import StateBlock from '../ui/StateBlock.svelte';
  import SkeletonRows from '../ui/SkeletonRows.svelte';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';

  type StatusF = S['StatusFilter'];
  const f = persisted;
  let items = $state<S['TestRow'][]>([]);
  let total = $state<number | null>(null);
  let matched = $state(0);
  let nextOffset = $state<number | null>(null);
  let loading = $state(true);
  let loadingMore = $state(false);
  let error = $state<unknown>(null);
  let selected = $state<number[]>([]);
  let sheet = $state(false);
  let statusOpen = $state(false);
  let ownerOpen = $state(false);
  let search = $state(f.q);
  let grid = $state<HTMLTableElement>();
  let sentinel = $state<HTMLDivElement>();

  const facets = $derived(ui.facets);
  $effect(() => {
    unwrap(api.GET('/api/v1/projects/{p}/tests/facets', { params: { path: { p: session.slug } } }))
      .then((x) => (ui.facets = x))
      .catch(() => {});
  });

  function query(offset: number) {
    return {
      path: { p: session.slug },
      query: {
        q: f.q || undefined,
        status: f.status.length ? (f.status as StatusF[]) : undefined,
        suite: f.suite.length ? f.suite : undefined,
        owner: f.owner.length ? f.owner : undefined,
        sort: f.sort,
        offset,
        limit: 100,
      },
    };
  }
  let seq = 0;
  async function load() {
    const my = ++seq;
    loading = true;
    error = null;
    try {
      const r = await unwrap(api.GET('/api/v1/projects/{p}/tests', { params: query(0) }));
      if (my !== seq) return;
      items = r.items;
      total = r.total;
      matched = r.matched;
      nextOffset = r.next_offset;
      ui.testOrder = r.items.map((t) => t.id);
      f.focus = Math.min(f.focus, Math.max(0, r.items.length - 1));
    } catch (e) {
      if (my === seq) error = e;
    } finally {
      if (my === seq) loading = false;
    }
  }
  async function more() {
    if (nextOffset == null || loadingMore) return;
    loadingMore = true;
    try {
      const r = await unwrap(api.GET('/api/v1/projects/{p}/tests', { params: query(nextOffset) }));
      const seen = new Set(items.map((t) => t.id));
      items = [...items, ...r.items.filter((t) => !seen.has(t.id))];
      nextOffset = r.next_offset;
      ui.testOrder = items.map((t) => t.id);
    } catch {
      nextOffset = null;
    } finally {
      loadingMore = false;
    }
  }

  // Reload on any filter change (search is debounced).
  $effect(() => {
    void [f.q, f.status.length, f.suite.length, f.owner.length, f.sort, ...f.status, ...f.suite, ...f.owner];
    untrack(() => void load());
  });
  let searchTimer: ReturnType<typeof setTimeout>;
  $effect(() => {
    const s = search;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => (f.q = s.trim()), 200);
    return () => clearTimeout(searchTimer);
  });
  $effect(() => {
    if (!sentinel) return;
    const io = new IntersectionObserver((es) => es[0].isIntersecting && void more(), { rootMargin: '400px' });
    io.observe(sentinel);
    return () => io.disconnect();
  });

  function focusRow(i: number) {
    if (!items.length) return;
    f.focus = Math.max(0, Math.min(items.length - 1, i));
    queueMicrotask(() => grid?.querySelector<HTMLElement>(`tr[data-i="${f.focus}"]`)?.focus());
  }
  function open(i: number) {
    const t = items[i];
    if (t) router.navigate(`/tests/${t.id}`);
  }
  function toggleSel(id: number) {
    selected = selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id];
  }
  function quarantine() {
    const ids = selected.length ? selected : items[f.focus] ? [items[f.focus].id] : [];
    if (!ids.length) return;
    const one = items.find((t) => t.id === ids[0]);
    if (ids.length === 1 && one?.quarantine && one.quarantine.state !== 'expired') {
      router.navigate(`/tests/${one.id}`);
      return;
    }
    ui.quarantine = {
      ids,
      label: ids.length === 1 && one ? one.name : `${ids.length} tests`,
      owner: ids.length === 1 ? (one?.owner ?? null) : null,
      onDone: () => {
        selected = [];
        void load();
      },
    };
  }
  function clear() {
    f.status = [];
    f.suite = [];
    f.owner = [];
    search = '';
    f.q = '';
  }
  $effect(() =>
    onKeys((e) => {
      switch (e.key) {
        case 'j':
          focusRow(f.focus + 1);
          return true;
        case 'k':
          focusRow(f.focus - 1);
          return true;
        case 'Enter':
          if ((e.target as HTMLElement).closest('tr[data-i]')) {
            open(f.focus);
            return true;
          }
          return;
        case 'x':
          if (items[f.focus]) toggleSel(items[f.focus].id);
          return true;
        case 'q':
          quarantine();
          return true;
        case 'o':
          ownerOpen = true;
          return true;
        case 's':
          statusOpen = true;
          return true;
      }
    }),
  );
  function gridKey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      focusRow(f.focus + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      focusRow(f.focus - 1);
    } else if (e.key === 'Home') {
      e.preventDefault();
      focusRow(0);
    } else if (e.key === 'End') {
      e.preventDefault();
      focusRow(items.length - 1);
    }
  }

  const statusOptions = $derived(
    (
      facets?.statuses ?? [
        { value: 'flaky', count: 0 },
        { value: 'broken', count: 0 },
        { value: 'quarantined', count: 0 },
        { value: 'healthy', count: 0 },
      ]
    ).map((s) => ({ ...s })),
  );
  const filtered = $derived(f.q !== '' || f.status.length + f.suite.length + f.owner.length > 0);
  function sortBtn(key: typeof f.sort) {
    f.sort = f.sort === key ? 'worst' : key;
  }
  const ariaSort = (key: typeof f.sort) =>
    f.sort === key ? (key === 'name' ? 'ascending' : 'descending') : undefined;
</script>

<div class="page">
  <header class="page-h">
    <div>
      <h1>Tests</h1>
      <p class="sub mt-0.5">Every test Heisen has seen. Flaky first.</p>
    </div>
  </header>

  <div class="mb-3 flex flex-wrap items-center gap-2">
    <div class="relative w-full sm:w-72">
      <span class="pointer-events-none absolute inset-y-0 left-2.5 grid place-items-center text-muted">
        <Icon name="search" size={14} />
      </span>
      <input
        class="input pl-8"
        type="search"
        placeholder="Search tests"
        aria-label="Search tests (press /)"
        data-search
        bind:value={search}
      />
      <kbd class="kbd absolute top-1/2 right-2 -translate-y-1/2 max-sm:hidden">/</kbd>
    </div>
    <div class="flex gap-2 max-sm:hidden">
      <FacetMenu label="Status" options={statusOptions} bind:selected={f.status} bind:open={statusOpen} />
      <FacetMenu label="Suite" options={facets?.suites ?? []} bind:selected={f.suite} searchable />
      <FacetMenu
        label="Owner"
        options={facets?.owners ?? []}
        bind:selected={f.owner}
        bind:open={ownerOpen}
        searchable
      />
    </div>
    <button class="btn btn-secondary sm:hidden" onclick={() => (sheet = true)}>
      <Icon name="filter" />Filters{#if f.status.length + f.suite.length + f.owner.length}<span
          class="mono text-accent"
        >
          {f.status.length + f.suite.length + f.owner.length}
        </span>{/if}
    </button>
    {#if filtered}<button class="btn btn-ghost btn-sm" onclick={clear}>Clear filters</button>{/if}
    <span class="mono ml-auto text-xs text-muted" aria-live="polite">
      {#if total != null}{num(filtered ? matched : total)} of {num(total)}{/if}
    </span>
  </div>

  {#if selected.length}
    <div
      class="mb-3 flex items-center gap-3 rounded-[8px] border border-accent bg-accent-soft px-3 py-2 text-sm"
    >
      <span>{selected.length} selected</span>
      <Button size="sm" variant="primary" onclick={quarantine}>Quarantine…</Button>
      <Button size="sm" variant="ghost" onclick={() => (selected = [])}>Clear selection</Button>
    </div>
  {/if}

  <div class="card overflow-hidden">
    {#if loading && !items.length && !error}
      <SkeletonRows rows={12} cols={6} />
    {:else if error}
      <StateBlock
        title="Couldn't load tests."
        body="The API didn't answer. Check that the Heisen server is running, then retry."
        {error}
        onretry={load}
      />
    {:else if total === 0}
      <StateBlock
        title="Nothing to analyze yet"
        body="Heisen needs a few CI runs to find flaky tests. Upload JUnit XML from CI and this page fills in."
      >
        {#snippet actions()}<a class="btn btn-primary" href="/runs">Set up ingest</a>{/snippet}
      </StateBlock>
    {:else if items.length === 0}
      <StateBlock title="No tests match these filters.">
        {#snippet actions()}<Button onclick={clear}>Clear filters</Button>{/snippet}
      </StateBlock>
    {:else}
      <div class="overflow-x-auto" class:opacity-60={loading}>
        <table
          bind:this={grid}
          class="tbl tests"
          role="grid"
          aria-label="Tests"
          aria-rowcount={(filtered ? matched : (total ?? items.length)) + 1}
          aria-multiselectable="true"
          onkeydown={gridKey}
        >
          <thead>
            <!-- svelte-ignore a11y_no_redundant_roles -->
            <tr role="row" aria-rowindex={1}>
              <th role="columnheader" scope="col" aria-sort={ariaSort('name')}>
                <button class="sort-btn" onclick={() => sortBtn('name')}>Test</button>
              </th>
              <th role="columnheader" scope="col">Status</th>
              <th role="columnheader" scope="col" aria-sort={ariaSort('flip_rate')}>
                <button class="sort-btn" onclick={() => sortBtn('flip_rate')}>Flip rate ±CI</button>
              </th>
              <th role="columnheader" scope="col" class="r">Evidence</th>
              <th role="columnheader" scope="col" aria-sort={ariaSort('last_flip')}>
                <button class="sort-btn" onclick={() => sortBtn('last_flip')}>Last flip</button>
              </th>
              <th role="columnheader" scope="col">Owner</th>
              <th role="columnheader" scope="col">Quarantine</th>
            </tr>
          </thead>
          <tbody>
            {#each items as t, i (t.id)}
              <!-- svelte-ignore a11y_no_redundant_roles -->
              <tr
                role="row"
                data-i={i}
                aria-rowindex={i + 2}
                aria-selected={selected.includes(t.id)}
                class:is-active={f.focus === i}
                tabindex={f.focus === i ? 0 : -1}
                onclick={() => open(i)}
                onfocus={() => (f.focus = i)}
              >
                <td role="gridcell" class="name">
                  <a
                    href="/tests/{t.id}"
                    tabindex="-1"
                    class="block truncate"
                    onclick={(e) => e.stopPropagation()}
                  >
                    <span class="mono text-xs text-muted">{t.suite}</span>
                    <span class="ml-1.5">{t.name}</span>
                  </a>
                </td>
                <td role="gridcell" class="st"><StatusBadge status={t.status} /></td>
                <td role="gridcell" class="fr">
                  {#if t.status === 'healthy' && t.flips === 0}<span class="mono text-muted">0%</span>{:else}
                    <WilsonCI
                      rate={t.flip_rate}
                      low={t.flip_ci_low}
                      high={t.flip_ci_high}
                      flips={t.flips}
                      runs={t.runs}
                    />
                  {/if}
                </td>
                <td role="gridcell" class="r mono ev">{t.evidence_pairs}</td>
                <td role="gridcell" class="lf text-muted">
                  {#if t.last_flip_at}<span title="Commit {sha7(t.last_flip_sha)}">
                      {relative(t.last_flip_at)}
                    </span>{:else}–{/if}
                </td>
                <td role="gridcell" class="ow">
                  <span class="inline-flex items-center gap-1.5">
                    <Avatar name={t.owner} />
                    <span class={t.owner ? '' : 'text-muted'}>{t.owner ?? 'unassigned'}</span>
                  </span>
                </td>
                <td role="gridcell" class="qb">
                  {#if t.quarantine}<QuarantineBadge
                      state={t.quarantine.state}
                      expiresAt={t.quarantine.expires_at}
                    />{/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <div bind:this={sentinel} class="h-px"></div>
      {#if loadingMore}<p class="py-3 text-center text-xs text-muted">Loading more…</p>{/if}
      {#if nextOffset == null && items.length > 30}
        <p class="py-3 text-center text-xs text-muted">End of list · {num(items.length)} tests</p>
      {/if}
    {/if}
  </div>
  <p class="mt-3 text-xs text-muted max-sm:hidden">
    <kbd class="kbd">j</kbd>/<kbd class="kbd">k</kbd> move · <kbd class="kbd">Enter</kbd> open ·
    <kbd class="kbd">x</kbd> select · <kbd class="kbd">q</kbd> quarantine · <kbd class="kbd">s</kbd> status ·
    <kbd class="kbd">o</kbd> owner
  </p>
</div>

<Drawer open={sheet} title="Filters" onclose={() => (sheet = false)}>
  <FacetMenu inline label="Status" options={statusOptions} bind:selected={f.status} />
  <FacetMenu inline label="Suite" options={facets?.suites ?? []} bind:selected={f.suite} searchable />
  <FacetMenu inline label="Owner" options={facets?.owners ?? []} bind:selected={f.owner} searchable />
  {#snippet footer()}
    <Button variant="primary" onclick={() => (sheet = false)}>Show {num(matched)} tests</Button>
    <Button variant="ghost" onclick={clear}>Clear filters</Button>
  {/snippet}
</Drawer>

<style>
  .tests tbody tr {
    cursor: pointer;
    outline: none;
  }
  .tests tbody tr:focus-visible {
    box-shadow:
      inset 2px 0 0 var(--h-accent),
      inset 0 0 0 2px var(--h-focus);
  }
  .tests .name {
    max-width: 420px;
    min-width: 240px;
  }
  @media (max-width: 639.98px) {
    .tests,
    .tests tbody {
      display: block;
    }
    .tests thead {
      display: none;
    }
    .tests tbody tr {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 6px 10px;
      padding: 10px 14px;
      border-bottom: 1px solid var(--h-border);
    }
    .tests td {
      display: block;
      height: auto;
      padding: 0;
      border: 0;
    }
    .tests .name {
      flex: 1 0 100%;
      min-width: 0;
      max-width: none;
    }
    .tests .name a {
      white-space: normal;
    }
    .tests .ev,
    .tests .lf {
      display: none;
    }
    .tests .ow {
      margin-left: auto;
    }
    .tests .ow span span:last-child {
      display: none;
    }
    .tests .fr :global(svg) {
      display: none;
    }
  }
</style>
