<script lang="ts">
  import { api, ApiError, unwrap } from '../lib/api/client';
  import type { ClassOverview, ClassSummary, RosterRow, Tier } from '../lib/api/types';
  import Banner from '../lib/components/Banner.svelte';
  import Button from '../lib/components/Button.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Select from '../lib/components/Select.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import SortHeader from '../lib/components/SortHeader.svelte';
  import Sparkline from '../lib/components/Sparkline.svelte';
  import TierChip from '../lib/components/TierChip.svelte';
  import TierGlyph from '../lib/components/TierGlyph.svelte';
  import { fmtDate, gradeName, joinOr, SEASON_LABEL, TIER_LABEL, TIERS } from '../lib/format';
  import { RowNav } from '../lib/grid.svelte';
  import { navigate, query, setQuery } from '../lib/router.svelte';
  import { dialogOpen, hasModifier, isTyping } from '../lib/shortcuts';

  let { classId }: { classId: string | null } = $props();

  type Filter = Tier | 'not_tested';
  let classes = $state<ClassSummary[] | null>(null);
  let data = $state<ClassOverview | null>(null);
  let loading = $state(true);
  let error = $state<'classes' | 'overview' | null>(null);
  let filters = $state<Filter[]>([]);
  let search = $state('');
  let sort = $state<{ key: string; dir: 'asc' | 'desc' }>({ key: 'name', dir: 'asc' });

  const windowParam = $derived(query().get('window'));
  const currentClass = $derived(data?.class ?? classes?.find((c) => c.id === classId) ?? null);

  async function loadClasses() {
    try {
      const res = await unwrap(api.GET('/api/v1/classes'));
      classes = res.classes;
      if (!classId) {
        const first = res.classes[0];
        if (first) navigate(`/classes/${first.id}`, { replace: true });
        else loading = false;
      }
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) {
        error = 'classes';
        loading = false;
      }
    }
  }

  async function loadOverview(id: string, win: string | null) {
    loading = true;
    error = null;
    try {
      data = await unwrap(
        api.GET('/api/v1/classes/{classId}/overview', { params: { path: { classId: id }, query: win ? { window_id: win } : {} } }),
      );
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) error = 'overview';
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void loadClasses();
  });
  $effect(() => {
    if (classId) void loadOverview(classId, windowParam);
  });
  $effect(() => {
    document.title = `${currentClass?.name ?? 'Class overview'} · Cairn`;
  });

  const openWindow = $derived(data?.windows.find((w) => w.status === 'open') ?? null);
  const selectedWindow = $derived(data?.windows.find((w) => w.id === data?.window_id) ?? null);

  function rowTier(r: RosterRow): Filter {
    return r.result?.tier ?? 'not_tested';
  }
  const rows = $derived.by(() => {
    if (!data) return [] as RosterRow[];
    const q = search.trim().toLowerCase();
    let list = data.rows.filter((r) => (filters.length === 0 || filters.includes(rowTier(r))) && (!q || `${r.first_name} ${r.last_name}`.toLowerCase().includes(q)));
    const dir = sort.dir === 'asc' ? 1 : -1;
    const nullLast = (a: number | null | undefined, b: number | null | undefined) =>
      a == null && b == null ? 0 : a == null ? 1 : b == null ? -1 : (a - b) * dir;
    list = [...list].sort((a, b) => {
      switch (sort.key) {
        case 'cs':
          return nullLast(a.result?.cs, b.result?.cs);
        case 'percentile':
          return nullLast(a.result?.percentile, b.result?.percentile);
        case 'tier':
          return nullLast(a.result ? TIERS.indexOf(a.result.tier) : null, b.result ? TIERS.indexOf(b.result.tier) : null);
        case 'last':
          return nullLast(a.last_tested_at ? Date.parse(a.last_tested_at) : null, b.last_tested_at ? Date.parse(b.last_tested_at) : null);
        default:
          return `${a.last_name} ${a.first_name}`.localeCompare(`${b.last_name} ${b.first_name}`) * dir;
      }
    });
    return list;
  });

  const nav = new RowNav(
    () => rows.length,
    (i) => {
      const r = rows[i];
      if (r) navigate(`/students/${r.student_id}`);
    },
  );
  $effect(() => {
    if (nav.active >= rows.length) nav.active = Math.max(0, rows.length - 1);
  });

  function onsort(key: string) {
    sort = sort.key === key ? { key, dir: sort.dir === 'asc' ? 'desc' : 'asc' } : { key, dir: key === 'name' ? 'asc' : 'desc' };
  }
  function toggle(f: Filter) {
    filters = filters.includes(f) ? filters.filter((x) => x !== f) : [...filters, f];
  }
  function clearFilters() {
    filters = [];
    search = '';
  }
  function setWindow(id: string) {
    setQuery({ window: id });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || isTyping(e) || hasModifier(e) || dialogOpen() || !data) return;
    if (nav.enterFromPage(e)) return;
    const n = Number(e.key);
    if (n >= 1 && n <= 4) {
      e.preventDefault();
      toggle(TIERS[n - 1] as Tier);
    } else if (e.key === 'w' && data.windows.length > 1) {
      e.preventDefault();
      const i = data.windows.findIndex((w) => w.id === data?.window_id);
      const next = data.windows[(i + 1) % data.windows.length];
      if (next) setWindow(next.id);
    }
  }

  const dist = $derived(data?.distribution);
  const distTotal = $derived(dist ? dist.on_track + dist.watch + dist.support + dist.intensive + dist.not_tested : 0);
  const segments = $derived(
    dist
      ? ([...TIERS.map((t) => ({ key: t as Filter, count: dist[t] })), { key: 'not_tested' as Filter, count: dist.not_tested }] as { key: Filter; count: number }[])
      : [],
  );
  const segClass: Record<Filter, { off: string; on: string }> = {
    on_track: { off: 'bg-tier-ontrack-bg text-tier-ontrack-fg', on: 'bg-tier-ontrack text-on-tier-ontrack' },
    watch: { off: 'bg-tier-watch-bg text-tier-watch-fg', on: 'bg-tier-watch text-on-tier-watch' },
    support: { off: 'bg-tier-support-bg text-tier-support-fg', on: 'bg-tier-support text-on-tier-support' },
    intensive: { off: 'bg-tier-intensive-bg text-tier-intensive-fg', on: 'bg-tier-intensive text-on-tier-intensive' },
    not_tested: { off: 'bg-bg-sunk text-muted', on: 'bg-muted text-surface' },
  };
  const filterLabel = (f: Filter) => (f === 'not_tested' ? 'Not tested' : TIER_LABEL[f]);
  const emptyMessage = $derived(
    search.trim() && filters.length === 0
      ? `No students match “${search.trim()}”.`
      : filters.length > 0
        ? `No ${filters.length === 1 && filters[0] === 'not_tested' ? 'untested students' : `students in ${joinOr(filters.filter((f) => f !== 'not_tested').map(filterLabel))}`}${search.trim() ? ` matching “${search.trim()}”` : ''} this window.`
        : '',
  );
</script>

<svelte:window {onkeydown} />

<div class="flex flex-col gap-6" aria-busy={loading}>
  <header class="flex flex-wrap items-end justify-between gap-4">
    <div class="min-w-0">
      <h1 class="font-display text-2xl font-extrabold">{currentClass?.name ?? 'Class overview'}</h1>
      <p class="mt-0.5 text-sm text-muted">
        {#if currentClass}{gradeName(currentClass.grade)} · {currentClass.school_name}{:else}&nbsp;{/if}
      </p>
    </div>
    <div class="flex flex-wrap items-end gap-4">
      {#if classes && classes.length > 1 && classId}
        <Select label="Class" hideLabel value={classId} options={classes.map((c) => ({ value: c.id, label: `${c.name} · ${gradeName(c.grade)}` }))} onchange={(e) => navigate(`/classes/${(e.currentTarget as HTMLSelectElement).value}`)} class="w-56" />
      {/if}
      {#if data && data.windows.length > 0}
        <Segmented
          label="Screening window"
          value={data.window_id}
          options={data.windows.map((w) => ({ value: w.id, label: SEASON_LABEL[w.season] ?? w.name, hint: `${w.name} (${w.status})` }))}
          onchange={setWindow}
        />
      {/if}
    </div>
  </header>

  {#if data && !loading}
    <p class="-mt-3 text-sm" data-testid="window-status">
      {#if openWindow}
        <span class="inline-flex items-center gap-2 font-semibold"><span class="size-2 rounded-pill bg-success" aria-hidden="true"></span>Screening open: {openWindow.name}{#if openWindow.id === data.window_id}, {data.progress.tested} of {data.progress.total} done{/if}</span>
        {#if openWindow.id !== data.window_id && selectedWindow}<span class="text-muted"> · Showing {selectedWindow.name}: {data.progress.tested} of {data.progress.total} tested</span>{/if}
      {:else}
        <span class="text-muted">No screening window is open.{#if selectedWindow}&nbsp;Showing {selectedWindow.name}: {data.progress.tested} of {data.progress.total} tested.{/if}</span>
      {/if}
    </p>
  {/if}

  {#if error}
    <Banner message="Could not load {currentClass?.name ?? 'this class'}. Try again." onretry={() => (error === 'classes' ? loadClasses() : classId && loadOverview(classId, windowParam))} />
  {:else if !loading && classes && classes.length === 0}
    <div class="card p-10 text-center"><p>You have no classes yet. Ask your administrator to add a roster.</p></div>
  {:else if loading || !data}
    <Skeleton class="h-12 w-full rounded-md" />
    <div class="card overflow-hidden">
      {#each Array(8) as _, i (i)}<div class="flex h-11 items-center gap-6 border-b border-border px-4"><Skeleton class="h-3 w-40" /><Skeleton class="h-3 w-12" /><Skeleton class="h-3 w-12" /><Skeleton class="h-5 w-20 rounded-pill" /><Skeleton class="h-3 w-24" /></div>{/each}
    </div>
  {:else if data.rows.length === 0}
    <div class="card p-10 text-center"><p>This class has no students yet. Ask your administrator to add a roster.</p></div>
  {:else}
    <div role="group" aria-label="Tier distribution" class="flex h-12 w-full gap-0.5 overflow-hidden rounded-md">
      {#each segments as s (s.key)}
        {@const on = filters.includes(s.key)}
        {@const pct = distTotal ? Math.round((s.count / distTotal) * 100) : 0}
        <button
          type="button"
          aria-pressed={on}
          aria-keyshortcuts={s.key === 'not_tested' ? undefined : String(TIERS.indexOf(s.key as Tier) + 1)}
          class="flex min-w-24 items-center justify-center gap-1.5 px-2 text-sm font-semibold whitespace-nowrap transition-opacity duration-200 {on ? segClass[s.key].on : segClass[s.key].off} "
          style="flex-grow: {Math.max(s.count, 0.0001)}"
          onclick={() => toggle(s.key)}
        >
          {#if s.key !== 'not_tested'}<TierGlyph tier={s.key} class="text-xs" />{/if}
          <span class="truncate">{s.key === 'not_tested' ? 'Not tested' : TIER_LABEL[s.key]}</span>
          <span class="num">{s.count}<span class="sr-only"> students,</span></span>
          <span class="num font-normal">{pct}%</span>
        </button>
      {/each}
    </div>

    <div class="flex flex-wrap items-center gap-3">
      <label class="relative">
        <span class="sr-only">Search students</span>
        <Icon name="search" class="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-muted" />
        <input data-search type="search" bind:value={search} placeholder="Search students" class="field h-9 w-64 rounded-md border border-border-strong bg-surface pr-3 pl-9 text-sm" />
      </label>
      {#each filters as f (f)}
        <button type="button" class="inline-flex h-7 items-center gap-1.5 rounded-pill border border-border-strong bg-surface px-3 text-sm font-semibold" onclick={() => toggle(f)} aria-label="Remove filter {filterLabel(f)}">
          {#if f !== 'not_tested'}<TierGlyph tier={f} class="text-xs" />{/if}{filterLabel(f)}<Icon name="close" size={12} />
        </button>
      {/each}
      {#if filters.length > 0 || search}<Button variant="ghost" size="sm" onclick={clearFilters}>Clear filter</Button>{/if}
      <span class="ml-auto text-sm text-muted" aria-live="polite">{rows.length} of {data.rows.length} students</span>
    </div>

    <div class="card overflow-x-auto">
      <table role="grid" aria-rowcount={rows.length + 1} aria-label="Roster, {selectedWindow?.name ?? ''} window" class="w-full text-sm">
        <thead class="sticky top-0 bg-surface text-muted">
          <tr class="h-10 border-b border-border">
            <SortHeader label="Student" key="name" {sort} {onsort} />
            <SortHeader label="Latest CS" key="cs" {sort} {onsort} align="right" />
            <SortHeader label="Percentile" key="percentile" {sort} {onsort} align="right" />
            <SortHeader label="Tier" key="tier" {sort} {onsort} />
            <th scope="col" class="px-3 text-left font-semibold">Growth</th>
            <SortHeader label="Last tested" key="last" {sort} {onsort} align="right" />
            <th scope="col" class="px-3 text-right font-semibold"><span class="sr-only">Actions</span></th>
          </tr>
        </thead>
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <tbody bind:this={nav.container} onkeydown={nav.onkeydown}>
          {#each rows as r, i (r.student_id)}
            <tr
              class="grid-row cursor-pointer"
              data-row={i}
              data-active={nav.active === i}
              tabindex={nav.active === i ? 0 : -1}
              aria-rowindex={i + 2}
              onfocus={() => (nav.active = i)}
              onclick={(e) => { if (!(e.target as HTMLElement).closest('a,button')) navigate(`/students/${r.student_id}`); }}
            >
              <td class="px-3 font-semibold"><a href="/students/{r.student_id}" tabindex="-1" class="hover:underline">{r.first_name} {r.last_name}</a></td>
              <td class="px-3 text-right num">{r.result ? r.result.cs : '–'}</td>
              <td class="px-3 text-right num">{r.result ? r.result.percentile : '–'}</td>
              <td class="px-3"><TierChip tier={r.result?.tier ?? null} size="sm" /></td>
              <td class="px-3"><Sparkline values={r.sparkline} /></td>
              <td class="px-3 text-right text-muted num">{fmtDate(r.last_tested_at)}</td>
              <td class="px-3 text-right">
                {#if r.open_session_id}
                  <a class="link text-sm" tabindex="-1" href="/test/{r.open_session_id}">Resume test</a>
                {:else if !r.result}
                  <a class="link text-sm" tabindex="-1" href="/test/new?student={r.student_id}&kind=screening">Start test</a>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if rows.length === 0}
        <div class="flex flex-col items-center gap-3 p-10 text-center">
          <p>{emptyMessage}</p>
          <Button onclick={clearFilters}>Clear filter</Button>
        </div>
      {/if}
    </div>
  {/if}
</div>
