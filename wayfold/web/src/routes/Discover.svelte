<script lang="ts">
  import { link, router } from '../lib/router.svelte';
  import { pathTripId } from './index';
  import { wf, type RankQuery } from '../lib/api/wayfold';
  import { reason } from '../lib/api/client';
  import type { PlaceKind, RankResult, Tag } from '../lib/api/types';
  import { KINDS, TAGS } from '../lib/api/types';
  import { catalog, tripContext } from '../lib/stores/trip.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { draft } from '../lib/planner/draft.svelte';
  import { dollars, plural } from '../lib/format';
  import { kindLabel } from '../lib/visual';
  import { isTyping } from '../lib/components/rowNav';
  import PlaceCard from '../lib/components/PlaceCard.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Button from '../lib/components/Button.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Spinner from '../lib/components/Spinner.svelte';

  const tripId = $derived(pathTripId(router.path));
  const trip = $derived(tripContext.trip && tripContext.trip.id === tripId ? tripContext.trip : null);
  $effect(() => {
    void catalog.loadMap();
  });
  $effect(() => {
    if (trip) void draft.ensure(trip.id, trip.days);
  });

  // ---- filters (synced to the URL query)
  const qp = router.query;
  let q = $state(qp.get('q') ?? '');
  let kinds = $state<PlaceKind[]>(qp.getAll('kind').filter((k): k is PlaceKind => (KINDS as string[]).includes(k)));
  let district = $state(qp.get('district') ?? '');
  let tags = $state<Tag[]>(qp.getAll('tag').filter((t): t is Tag => (TAGS as string[]).includes(t)));
  let price = $state(qp.get('price') ?? '4');
  let sort = $state<'match' | 'distance' | 'rating'>((qp.get('sort') as 'match' | 'distance' | 'rating') ?? 'match');
  let search: HTMLInputElement | null = $state(null);

  let result = $state<RankResult | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);
  let seq = 0;

  const query = $derived<RankQuery>({
    q: q.trim() || undefined,
    kind: kinds.length ? kinds : undefined,
    district_id: district ? Number(district) : undefined,
    tag: tags.length ? tags : undefined,
    max_price: price !== '4' ? Number(price) : undefined,
    sort,
    limit: 60,
  });
  const filtered = $derived(Boolean(query.q || query.kind || query.district_id || query.tag || query.max_price != null));

  let debounce: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const id = tripId;
    const qq = $state.snapshot(query) as RankQuery;
    if (id == null) return;
    clearTimeout(debounce);
    debounce = setTimeout(() => void run(id, qq), 200);
    const params = new URLSearchParams();
    if (qq.q) params.set('q', qq.q);
    for (const k of qq.kind ?? []) params.append('kind', k);
    if (qq.district_id) params.set('district', String(qq.district_id));
    for (const t of qq.tag ?? []) params.append('tag', t);
    if (qq.max_price != null) params.set('price', String(qq.max_price));
    if (sort !== 'match') params.set('sort', sort);
    const s = params.toString();
    if (s !== location.search.replace(/^\?/, '')) history.replaceState(null, '', location.pathname + (s ? `?${s}` : ''));
  });
  async function run(id: number, qq: RankQuery) {
    const my = ++seq;
    loading = true;
    error = null;
    try {
      const r = await wf.rank(id, qq);
      if (my === seq) result = r;
    } catch (e) {
      if (my === seq) error = reason(e);
    } finally {
      if (my === seq) loading = false;
    }
  }
  function clear() {
    q = '';
    kinds = [];
    district = '';
    tags = [];
    price = '4';
  }
  function toggleKind(k: PlaceKind) {
    kinds = kinds.includes(k) ? kinds.filter((x) => x !== k) : [...kinds, k];
  }
  function toggleTag(t: Tag) {
    tags = tags.includes(t) ? tags.filter((x) => x !== t) : [...tags, t];
  }

  // ---- add to draft
  let lastDay = $state(0);
  function add(placeId: number, day: number) {
    const r = result?.items.find((x) => x.place.id === placeId);
    if (!r || !trip) return;
    const { id, name, kind, x_m, y_m } = r.place;
    const at = draft.add(placeId, day, { id, name, kind, x_m, y_m });
    if (!at) return;
    lastDay = day;
    toasts.success(`Added ${name} to Day ${day + 1}.`, { label: 'View in planner', run: () => router.go(`/trips/${trip.id}`) });
  }
  const plannedDay = (placeId: number) => (draft.tripId === trip?.id ? (draft.find(placeId)?.day ?? null) : null);
  const summary = $derived.by(() => {
    const d = draft.layout.days[lastDay];
    const ev = draft.evaluation?.days.find((x) => x.day_index === lastDay);
    return d ? `Day ${lastDay + 1}: ${plural(d.stops.length, 'stop')} · ${dollars(ev?.spend_cents ?? 0)}` : '';
  });

  // ---- keys: "/" search, J/K or Up/Down move between cards, A opens the day select, 1-7 adds
  let list: HTMLUListElement | null = $state(null);
  function cards() {
    return Array.from(list?.querySelectorAll<HTMLElement>('li[data-place]') ?? []);
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.metaKey || e.ctrlKey || e.altKey || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === '/' && !isTyping(e)) {
      e.preventDefault();
      search?.focus();
      return;
    }
    const card = (e.target as Element).closest?.('li[data-place]') as HTMLElement | null;
    if (!card || (isTyping(e) && !(e.target as Element).matches('[data-day-select]'))) return;
    const all = cards();
    const i = all.indexOf(card);
    if (['j', 'ArrowDown', 'k', 'ArrowUp'].includes(e.key) && !(e.target as Element).matches('select')) {
      e.preventDefault();
      all[Math.max(0, Math.min(all.length - 1, i + (e.key === 'j' || e.key === 'ArrowDown' ? 1 : -1)))]?.focus();
    } else if (e.key === 'a') {
      e.preventDefault();
      card.querySelector<HTMLSelectElement>('[data-day-select]')?.focus();
    } else if (/^[1-7]$/.test(e.key) && trip && Number(e.key) <= trip.days) {
      e.preventDefault();
      add(Number(card.dataset.place), Number(e.key) - 1);
    }
  }
  const districts = $derived([{ value: '', label: 'All districts' }, ...(catalog.map?.districts ?? []).map((d) => ({ value: String(d.id), label: d.name }))]);
</script>

<svelte:window {onkeydown} />

<div class="grid min-h-0 flex-1 grid-cols-1 md:grid-cols-[16rem_1fr]">
  <aside class="flex flex-col gap-4 border-r border-line bg-surface p-4" aria-label="Filters">
    <Input label="Search" type="search" bind:value={q} bind:el={search} placeholder="Name contains" helper="Press / to focus" />
    <fieldset>
      <legend class="mb-1 text-xs font-semibold text-ink-2">Kind</legend>
      {#each KINDS.filter((k) => k !== 'stay') as k (k)}
        <label class="flex items-center gap-2 py-0.5"><input type="checkbox" checked={kinds.includes(k)} onchange={() => toggleKind(k)} />{kindLabel[k]}</label>
      {/each}
    </fieldset>
    <Select label="District" options={districts} bind:value={district} />
    <fieldset>
      <legend class="mb-1 text-xs font-semibold text-ink-2">Tags</legend>
      <div class="flex flex-wrap gap-1">
        {#each TAGS as t (t)}
          <button type="button" aria-pressed={tags.includes(t)} onclick={() => toggleTag(t)} class="rounded-pill border px-2 text-xs {tags.includes(t) ? 'border-accent bg-accent-soft font-semibold text-accent-ink' : 'border-line-strong text-ink-2'}">{t}</button>
        {/each}
      </div>
    </fieldset>
    <Segmented label="Max price" size="sm" options={['0', '1', '2', '3', '4'].map((v) => ({ value: v, label: v === '0' ? 'Free' : '$'.repeat(Number(v)) }))} bind:value={price} />
    {#if filtered}<Button size="sm" variant="ghost" onclick={clear}>Clear filters</Button>{/if}
  </aside>

  <section class="flex min-w-0 flex-col p-6 pb-20" aria-labelledby="discover-h">
    <div class="mb-4 flex flex-wrap items-center gap-3">
      <h1 id="discover-h" class="text-2xl">Discover</h1>
      {#if trip}<span class="text-ink-2">for {trip.title}</span>{/if}
      <span class="flex-1"></span>
      <span role="status" class="text-ink-2" data-testid="rank-count">
        {#if loading && !result}Ranking places...{:else if result}{plural(result.total, 'place')}, ranked by {sort === 'match' ? 'best match' : sort === 'distance' ? 'nearest to stay' : 'rating'}{/if}
      </span>
      <Select label="Sort" hideLabel options={[{ value: 'match', label: 'Best match' }, { value: 'distance', label: 'Nearest to stay' }, { value: 'rating', label: 'Rating' }]} bind:value={sort} />
    </div>

    {#if error}
      <ErrorState title="Places could not be ranked" message="Try again in a moment." onretry={() => tripId && run(tripId, query)} />
    {:else if !result || !trip}
      <ul class="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-4" aria-busy="true" aria-label="Loading places">
        {#each [0, 1, 2, 3, 4, 5] as i (i)}<li class="u-card grid gap-3 p-4"><Skeleton width="40%" /><Skeleton height={18} /><Skeleton width="70%" /><Skeleton height={30} /></li>{/each}
      </ul>
    {:else if !result.party_has_interests}
      <EmptyState title="Your party has no interests yet" message="Set interest weights on Party to rank places.">
        {#snippet action()}<Button variant="primary" onclick={() => router.go(`/trips/${trip.id}/party`)}>Open Party</Button>{/snippet}
      </EmptyState>
    {:else if result.items.length === 0}
      <EmptyState title="No places match" message="Remove a filter or widen the price range.">
        {#snippet action()}<Button onclick={clear}>Clear filters</Button>{/snippet}
      </EmptyState>
    {:else}
      <ul bind:this={list} class="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-4 {loading ? 'opacity-60' : ''}" aria-label="Ranked places">
        {#each result.items as r (r.place.id)}
          <li data-place={r.place.id} tabindex="-1" class="flex rounded-md [&>article]:flex-1" aria-label="{r.place.name}, score {r.score}">
            <PlaceCard ranked={r} members={trip.members} days={trip.days} plannedDay={plannedDay(r.place.id)} onadd={(d) => add(r.place.id, d)} />
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

{#if trip}
  <div class="fixed bottom-4 right-4 z-20 flex items-center gap-3 rounded-md border border-line bg-surface px-4 py-2 shadow-[var(--shadow-2)]" data-testid="mini-summary">
    {#if draft.evalStatus === 'pending'}<Spinner size={14} label="Checking plan" />{/if}
    <span class="num">{summary}</span>
    {#if draft.dirty}<span class="text-xs font-semibold text-warn-ink">Unsaved</span>{/if}
    <a href="/trips/{trip.id}" onclick={link} class="font-medium text-accent-ink underline">Back to planner</a>
  </div>
{/if}
