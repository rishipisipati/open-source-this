<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError, type S } from '../lib/api/client';
  import { navigate, href } from '../lib/router.svelte';
  import { clock, date, dateTime, int, plural } from '../lib/format';
  import { toasts } from '../lib/stores/toast.svelte';
  import { typing, dialogOpen, plainKey } from '../lib/stores/shortcuts.svelte';
  import Button from '../lib/components/Button.svelte';
  import Select from '../lib/components/Select.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Table from '../lib/components/Table.svelte';
  import Monogram from '../lib/components/Monogram.svelte';
  import Pill from '../lib/components/Pill.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import StateBlock from '../lib/components/StateBlock.svelte';
  import RowMenu from '../lib/components/RowMenu.svelte';

  type Sort = 'date' | 'hero' | 'result' | 'duration' | 'kda' | 'lh10' | 'moments';
  type ResultFilter = 'all' | 'win' | 'loss';

  let heroes = $state<S['HeroCount'][]>([]);
  let heroId = $state('');
  let result = $state<ResultFilter>('all');
  let sort = $state<Sort>('date');
  let order = $state<'asc' | 'desc'>('desc');

  let list = $state<S['MatchList'] | null>(null);
  let loading = $state(true);
  let failed = $state(false);
  let cursor = $state(0);
  let heroSelect: HTMLSelectElement | null = $state(null);
  let rows: HTMLTableRowElement[] = $state([]);

  let confirm = $state<S['MatchSummary'] | null>(null);
  let confirmOpen = $state(false);
  let deleting = $state(false);

  const filtered = $derived(heroId !== '' || result !== 'all');
  const items = $derived(list?.items ?? []);

  let ctrl: AbortController | null = null;
  async function load() {
    ctrl?.abort();
    const c = (ctrl = new AbortController());
    loading = true;
    failed = false;
    try {
      const query = {
        hero_id: heroId === '' ? undefined : Number(heroId),
        result: result === 'all' ? undefined : result,
        sort,
        order,
        limit: 500,
      };
      list = await unwrap(api.GET('/api/matches', { params: { query }, signal: c.signal }));
      cursor = Math.min(cursor, Math.max(0, list.items.length - 1));
    } catch (e) {
      if (e instanceof DOMException && e.name === 'AbortError') return;
      failed = true;
    } finally {
      if (ctrl === c) loading = false;
    }
  }

  onMount(() => {
    api.GET('/api/heroes').then((r) => (heroes = r.data ?? [])).catch(() => {});
  });

  // Reload when filters or sort change.
  $effect(() => {
    void heroId;
    void result;
    void sort;
    void order;
    void load();
  });

  function clearFilters() {
    heroId = '';
    result = 'all';
  }

  function sortBy(s: Sort) {
    if (sort === s) order = order === 'desc' ? 'asc' : 'desc';
    else {
      sort = s;
      order = s === 'hero' ? 'asc' : 'desc';
    }
  }

  function open(m: S['MatchSummary']) {
    navigate(`/matches/${m.id}`);
  }

  async function moveCursor(n: number) {
    if (items.length === 0) return;
    cursor = Math.max(0, Math.min(items.length - 1, n));
    await tick();
    rows[cursor]?.scrollIntoView({ block: 'nearest' });
  }

  function askDelete(m: S['MatchSummary']) {
    confirm = m;
    confirmOpen = true;
  }

  async function doDelete() {
    if (!confirm) return;
    deleting = true;
    try {
      await unwrap(api.DELETE('/api/matches/{id}', { params: { path: { id: confirm.id } } }));
      confirmOpen = false;
      toasts.show('success', 'Match deleted');
      await load();
    } catch (e) {
      confirmOpen = false;
      const p = e instanceof ApiError ? e.problem : null;
      toasts.show('error', p?.status === 409 ? "This match is still live, so it can't be deleted yet." : "Couldn't delete the match. Try again.");
    } finally {
      deleting = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && document.activeElement?.closest('[role="search"]')) {
      (document.activeElement as HTMLElement).blur();
      return;
    }
    if (typing(e) || !plainKey(e) || dialogOpen() || e.defaultPrevented) return;
    const inMenu = (e.target as HTMLElement)?.closest?.('[role="menu"], [role="radiogroup"]');
    if (inMenu) return;
    const m = items[cursor];
    switch (e.key) {
      case 'j':
        e.preventDefault();
        void moveCursor(cursor + 1);
        break;
      case 'k':
        e.preventDefault();
        void moveCursor(cursor - 1);
        break;
      case 'Enter':
        if ((e.target as HTMLElement)?.closest?.('a, button')) return;
        if (m) {
          e.preventDefault();
          open(m);
        }
        break;
      case '/':
        e.preventDefault();
        heroSelect?.focus();
        break;
      case 'w':
        result = result === 'win' ? 'all' : 'win';
        break;
      case 'l':
        result = result === 'loss' ? 'all' : 'loss';
        break;
      case 'x':
        if (m) askDelete(m);
        break;
    }
  }

  const heroOptions = $derived([{ value: '', label: 'All heroes' }, ...heroes.map((h) => ({ value: String(h.id), label: h.display_name }))]);
  const cols: { key: Sort; label: string; num?: boolean }[] = [
    { key: 'date', label: 'Date' },
    { key: 'hero', label: 'Hero' },
    { key: 'result', label: 'Result' },
    { key: 'duration', label: 'Duration', num: true },
    { key: 'kda', label: 'K/D/A', num: true },
    { key: 'lh10', label: 'LH@10', num: true },
    { key: 'moments', label: 'Moments', num: true },
  ];
</script>

<svelte:window onkeydown={onKey} />

<header class="mb-5 flex flex-wrap items-end justify-between gap-3">
  <div>
    <h1 class="text-2xl font-semibold">Matches</h1>
    <p class="text-muted" aria-live="polite">
      {#if list && !failed}{plural(list.total, 'match', 'matches')}{:else}Every game Fogline recorded{/if}
    </p>
  </div>
</header>

<div role="search" aria-label="Filter matches" class="mb-4 flex flex-wrap items-end gap-3">
  <Select id="hero-filter" label="Hero" hideLabel options={heroOptions} bind:value={heroId} bind:el={heroSelect} class="w-48" />
  <Segmented
    label="Result"
    bind:value={result}
    options={[
      { value: 'all', label: 'All' },
      { value: 'win', label: 'Wins' },
      { value: 'loss', label: 'Losses' },
    ]}
  />
  {#if filtered}<Button variant="ghost" onclick={clearFilters}>Clear filters</Button>{/if}
</div>

{#if failed}
  <StateBlock tone="error" title="Couldn't load your matches.">
    {#snippet actions()}<Button variant="primary" icon="refresh" onclick={load}>Try again</Button>{/snippet}
  </StateBlock>
{:else if loading && !list}
  <Skeleton label="Loading matches">
    <div class="overflow-hidden rounded-lg border border-line bg-surface">
      <div class="h-9 border-b border-line"></div>
      {#each Array(8) as _, i (i)}
        <div class="flex h-10 items-center gap-6 border-b border-line px-3 last:border-0">
          <div class="skeleton h-3 w-24"></div>
          <div class="skeleton h-3 w-36"></div>
          <div class="skeleton h-3 w-12"></div>
          <div class="skeleton ml-auto h-3 w-40"></div>
        </div>
      {/each}
    </div>
  </Skeleton>
{:else if list && list.total === 0 && !filtered}
  <StateBlock mark title="No matches yet" body="Play a game with the Fogline config installed, or run a simulated match from Setup.">
    {#snippet actions()}<Button variant="primary" href={href('/setup')}>Open setup</Button>{/snippet}
  </StateBlock>
{:else if list && items.length === 0}
  <StateBlock title="No matches fit these filters.">
    {#snippet actions()}<Button onclick={clearFilters}>Clear filters</Button>{/snippet}
  </StateBlock>
{:else}
  <div class={loading ? 'opacity-60' : ''}>
    <Table label="Recorded matches">
      {#snippet head()}
        <tr>
          {#each cols as c (c.key)}
            <th
              scope="col"
              class={c.num ? 'text-right' : ''}
              aria-sort={sort === c.key ? (order === 'asc' ? 'ascending' : 'descending') : undefined}
            >
              <button type="button" class="inline-flex items-center gap-1 uppercase hover:text-fg" onclick={() => sortBy(c.key)}>
                {c.label}
                {#if sort === c.key}<Icon name={order === 'asc' ? 'arrow-up' : 'arrow-down'} size={12} />{/if}
              </button>
            </th>
          {/each}
          <th scope="col"><span class="sr-only">Actions</span></th>
        </tr>
      {/snippet}
      {#snippet body()}
        {#each items as m, i (m.id)}
          {@const cur = i === cursor}
          <tr
            bind:this={rows[i]}
            aria-selected={cur}
            class="cursor-pointer {cur ? 'bg-accent-soft shadow-[inset_2px_0_0_var(--accent)]' : 'hover:bg-surface-2'}"
            onclick={() => {
              cursor = i;
              open(m);
            }}
          >
            <td class="num text-muted">{dateTime(m.started_at)}</td>
            <td>
              <a href={href(`/matches/${m.id}`)} class="hover:underline" onclick={(e) => e.stopPropagation()}>
                <Monogram hero={m.hero} size="sm" />
              </a>
            </td>
            <td>
              <span class="inline-flex items-center gap-2">
                <Pill result={m.result} />
                {#if m.status === 'incomplete'}<span class="text-xs text-muted">Incomplete</span>{/if}
              </span>
            </td>
            <td class="num text-right">{clock(m.duration_s)}</td>
            <td class="num text-right">{m.kills} / {m.deaths} / {m.assists}</td>
            <td class="num text-right">{m.lh10 ?? '–'}</td>
            <td class="num text-right">
              <span class="inline-flex items-center gap-1.5">
                {#if m.moments_count >= 5}<span class="size-1.5 rounded-full bg-warn" aria-hidden="true"></span>{/if}
                {int(m.moments_count)}
              </span>
            </td>
            <td class="w-20 text-right">
              <span class="inline-flex items-center gap-1">
                <RowMenu label="Actions for the {m.hero.display_name} game on {date(m.started_at)}" items={[{ label: 'Delete match', danger: true, run: () => askDelete(m) }]} />
                <Icon name="chevron-right" size={16} class="text-muted" />
              </span>
            </td>
          </tr>
        {/each}
      {/snippet}
    </Table>
  </div>
{/if}

<Modal bind:open={confirmOpen} title="Delete this match?" initialFocus="[data-cancel]">
  {#if confirm}
    <p class="text-sm text-muted">
      The {confirm.hero.display_name} game from {date(confirm.started_at)} (<span class="num">{clock(confirm.duration_s)}</span>) and its moments
      will be removed. This can't be undone.
    </p>
  {/if}
  {#snippet footer()}
    <Button data-cancel onclick={() => (confirmOpen = false)}>Cancel</Button>
    <Button variant="danger" loading={deleting} onclick={doDelete}>Delete match</Button>
  {/snippet}
</Modal>
