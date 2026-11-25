<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, reason, ApiError } from '../lib/api/client';
  import type { FacetValue, SavedSearch, SearchFilters, SearchRequest, SearchResponse } from '../lib/api/types';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { who } from '../lib/coding';
  import { date, int } from '../lib/format';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import CodeChips from '../lib/components/CodeChips.svelte';
  import ScoreBar from '../lib/components/ScoreBar.svelte';
  import Marked from '../lib/components/Marked.svelte';

  // Search: query bar + facets + highlighted hits. The server parses, ranks, counts and highlights.
  type Sort = SearchRequest['sort'];
  let q = $state(router.query.get('q') ?? '');
  let collapse = $state(true);
  let inclusive = $state(false);
  let sort = $state<Sort>('relevance');
  let custodians = $state<number[]>([]);
  let months = $state<string[]>([]);
  let hasAtt = $state<boolean | null>(null);
  let statuses = $state<NonNullable<SearchFilters['coding_status']>>([]);
  let tags = $state<string[]>([]);

  let res = $state<SearchResponse | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let qError = $state<string | null>(null);
  let ran = $state(false);
  let active = $state(0);
  let saved = $state<SavedSearch[] | null>(null);
  let savedError = $state<string | null>(null);
  let saveOpen = $state(false);
  let saveName = $state('');
  let saveErr = $state<string | null>(null);
  let saving = $state(false);
  let creating = $state(false);
  let helpOpen = $state(false);
  let showAll = $state(false);
  let qEl: HTMLInputElement | null = $state(null);
  let listEl: HTMLElement | null = $state(null);
  let seq = 0;

  function lastDay(ym: string): string {
    const [y, m] = ym.split('-').map(Number) as [number, number];
    return `${ym}-${String(new Date(Date.UTC(y, m, 0)).getUTCDate()).padStart(2, '0')}`;
  }
  function filters(): SearchFilters {
    const f: SearchFilters = {};
    if (custodians.length) f.custodian_ids = custodians;
    if (months.length) {
      const s = [...months].sort();
      f.date_from = `${s[0]}-01`;
      f.date_to = lastDay(s[s.length - 1] ?? '');
    }
    if (hasAtt != null) f.has_attachment = hasAtt;
    if (statuses.length) f.coding_status = statuses;
    if (tags.length) f.tags = tags;
    return f;
  }
  function request(): SearchRequest {
    return { q, filters: filters(), collapse_duplicates: collapse, inclusive_only: inclusive, sort, limit: 50 };
  }

  async function run() {
    const my = ++seq;
    ran = true;
    loading = true;
    error = null;
    qError = null;
    router.setQuery({ q: q || null });
    try {
      const r = await unwrap(api.POST('/api/search', { body: request() }));
      if (my !== seq) return;
      res = r;
      active = 0;
    } catch (e) {
      if (my !== seq) return;
      const field = e instanceof ApiError ? e.fieldErrors('q') : [];
      if (field.length) qError = field.join(' ');
      else error = reason(e);
    } finally {
      if (my === seq) loading = false;
    }
  }

  async function loadSaved() {
    savedError = null;
    try {
      saved = await unwrap(api.GET('/api/saved-searches'));
    } catch (e) {
      savedError = reason(e);
    }
  }
  onMount(() => {
    void loadSaved();
    if (q) void run();
    else qEl?.focus();
  });

  function toggle<T>(arr: T[], v: T): T[] {
    return arr.includes(v) ? arr.filter((x) => x !== v) : [...arr, v];
  }
  function refilter() {
    if (ran) void run();
  }
  function clearFilters() {
    custodians = [];
    months = [];
    hasAtt = null;
    statuses = [];
    tags = [];
    void run();
  }
  const filtered = $derived(custodians.length + months.length + statuses.length + tags.length + (hasAtt == null ? 0 : 1) > 0);

  function openHit(i: number) {
    const h = res?.hits[i];
    if (h) router.go(`/review?doc=${h.doc_id}${q ? `&q=${encodeURIComponent(q)}` : ''}`);
  }

  async function reviewThese() {
    if (!res) return;
    creating = true;
    try {
      const b = await unwrap(api.POST('/api/batches', { body: { name: q ? `Search: ${q.slice(0, 60)}` : 'Search results', search: request() } }));
      toasts.success(`Created batch “${b.name}” with ${int(b.item_count)} documents`);
      router.go(`/review?batch=${b.id}${q ? `&q=${encodeURIComponent(q)}` : ''}`);
    } catch (e) {
      toasts.error(`Couldn't create the batch. ${reason(e)}`);
    } finally {
      creating = false;
    }
  }

  async function saveSearch(e: SubmitEvent) {
    e.preventDefault();
    saveErr = null;
    if (!saveName.trim()) {
      saveErr = 'Give the search a name.';
      return;
    }
    saving = true;
    try {
      const s = await unwrap(api.POST('/api/saved-searches', { body: { name: saveName.trim(), q, filters: filters(), collapse_duplicates: collapse, inclusive_only: inclusive } }));
      saved = [s, ...(saved ?? [])];
      saveOpen = false;
      toasts.success(`Saved search “${s.name}”`);
    } catch (err) {
      saveErr = err instanceof ApiError && err.status === 409 ? 'A saved search with this name already exists.' : reason(err);
    } finally {
      saving = false;
    }
  }

  async function reviewSaved(s: SavedSearch) {
    try {
      const b = await unwrap(api.POST('/api/batches', { body: { name: s.name, saved_search_id: s.id } }));
      router.go(`/review?batch=${b.id}${s.q ? `&q=${encodeURIComponent(s.q)}` : ''}`);
    } catch (e) {
      toasts.error(`Couldn't create the batch. ${reason(e)}`);
    }
  }
  async function deleteSaved(s: SavedSearch) {
    try {
      await unwrap(api.DELETE('/api/saved-searches/{id}', { params: { path: { id: s.id } } }));
      saved = (saved ?? []).filter((x) => x.id !== s.id);
      toasts.success(`Deleted saved search “${s.name}”`);
    } catch (e) {
      toasts.error(`Couldn't delete “${s.name}”. ${reason(e)}`);
    }
  }
  function useSaved(s: SavedSearch) {
    q = s.q;
    collapse = s.collapse_duplicates;
    inclusive = s.inclusive_only;
    custodians = s.filters.custodian_ids ?? [];
    statuses = s.filters.coding_status ?? [];
    tags = s.filters.tags ?? [];
    hasAtt = s.filters.has_attachment ?? null;
    months = [];
    void run();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === '/' && !isTyping(e)) {
      e.preventDefault();
      qEl?.focus();
      return;
    }
    if (isTyping(e)) return;
    const n = res?.hits.length ?? 0;
    const inList = (e.target as HTMLElement).closest('[data-hits]');
    if (e.key === 'j' && n) active = Math.min(n - 1, active + 1);
    else if (e.key === 'k' && n) active = Math.max(0, active - 1);
    else if (e.key === 'o' || (e.key === 'Enter' && inList)) openHit(active);
    else if (e.key === 's' && res) saveOpen = true;
    else return;
    e.preventDefault();
    void tick().then(() => listEl?.querySelector(`[data-i="${active}"]`)?.scrollIntoView({ block: 'nearest' }));
  }

  const EXAMPLES = ['"penalty clause" AND invoice', 'from:coldwater.example has:attachment shipment', 'custodian:whitlock date:2025-03..2025-06 delay', 'code:responsive NOT lunch'];
  const monthMax = $derived(Math.max(1, ...(res?.facets.month ?? []).map((m) => m.count)));
  function facetBar(f: FacetValue[], v: FacetValue): string {
    const max = Math.max(1, ...f.map((x) => x.count));
    return `${Math.round((v.count / max) * 100)}%`;
  }
</script>

<svelte:window {onkeydown} />

<div class="flex min-h-0 flex-1 flex-col">
  <div class="flex flex-col gap-2 border-b border-line bg-surface px-5 py-3">
    <div class="flex items-center gap-3">
      <h1 class="text-lg font-semibold">Search</h1>
      <form role="search" aria-label="Documents" class="relative flex flex-1 items-center gap-2" onsubmit={(e) => { e.preventDefault(); void run(); }}>
        <label for="search-q" class="sr-only">Query</label>
        <input
          id="search-q"
          bind:this={qEl}
          bind:value={q}
          class="u-input h-9 flex-1 font-mono {qError ? 'u-invalid' : ''}"
          placeholder="&quot;penalty clause&quot; AND from:coldwater.example"
          aria-invalid={qError ? 'true' : undefined}
          aria-describedby={qError ? 'q-err' : undefined}
          autocomplete="off"
        />
        <Button variant="primary" type="submit" class="h-9">Search</Button>
        <Button variant="ghost" class="h-9" aria-expanded={helpOpen} aria-controls="q-help" onclick={() => (helpOpen = !helpOpen)}>Syntax</Button>
        {#if helpOpen}
          <div id="q-help" class="absolute right-0 top-11 z-20 w-[420px] rounded-md border border-line bg-surface p-3 text-xs shadow-[var(--shadow-2)]">
            <dl class="grid grid-cols-[150px_1fr] gap-x-3 gap-y-1">
              <dt class="font-mono">"exact phrase"</dt><dd class="text-ink-2">Words in this order</dd>
              <dt class="font-mono">AND · OR · NOT</dt><dd class="text-ink-2">Combine terms (AND is default)</dd>
              <dt class="font-mono">from: to:</dt><dd class="text-ink-2">Sender or recipient name or address</dd>
              <dt class="font-mono">custodian:</dt><dd class="text-ink-2">Whose mailbox held it</dd>
              <dt class="font-mono">date:2024-03..2024-06</dt><dd class="text-ink-2">Month range, inclusive</dd>
              <dt class="font-mono">has:attachment</dt><dd class="text-ink-2">Messages with attachments</dd>
              <dt class="font-mono">tag: code:responsive</dt><dd class="text-ink-2">Tag or coding status</dd>
            </dl>
          </div>
        {/if}
      </form>
    </div>
    {#if qError}<p id="q-err" class="text-xs text-danger-ink" role="alert">Query syntax: {qError}</p>{/if}
    <div class="flex flex-wrap items-center gap-4 text-sm">
      <label class="flex items-center gap-1.5"><input type="checkbox" bind:checked={collapse} onchange={refilter} /> Collapse duplicates</label>
      <label class="flex items-center gap-1.5"><input type="checkbox" bind:checked={inclusive} onchange={refilter} /> Inclusive only</label>
      <div class="w-44"><Select label="Sort" hideLabel bind:value={sort} onchange={refilter} options={[{ value: 'relevance', label: 'Sort: relevance' }, { value: 'date_desc', label: 'Sort: newest' }, { value: 'date_asc', label: 'Sort: oldest' }, { value: 'score', label: 'Sort: predicted score' }]} /></div>
      <span class="flex-1"></span>
      {#if res}
        <span class="text-xs text-ink-2" aria-live="polite"><span class="num font-mono">{int(res.total)}</span> documents · {res.took_ms} ms</span>
        <Button onclick={() => { saveName = q; saveErr = null; saveOpen = true; }} aria-keyshortcuts="s">Save search</Button>
        <Button variant="primary" loading={creating} disabled={res.total === 0} onclick={reviewThese}>Review these ({int(res.total)})</Button>
      {/if}
    </div>
  </div>

  <div class="flex min-h-0 flex-1">
    <aside aria-label="Facets" class="w-[260px] flex-none overflow-auto border-r border-line bg-surface p-3 text-sm">
      {#if !res}
        <p class="text-xs text-ink-3">Facets appear after a search.</p>
      {:else}
        <fieldset class="mb-4">
          <legend class="u-section-h mt-0">Custodian</legend>
          {#each showAll ? res.facets.custodian : res.facets.custodian.slice(0, 8) as v (v.value)}
            <label class="relative flex h-6 items-center gap-2">
              <span class="absolute inset-y-1 right-0 bg-surface-3" style="width: {facetBar(res.facets.custodian, v)}; max-width: 40%" aria-hidden="true"></span>
              <input type="checkbox" checked={custodians.includes(Number(v.value))} onchange={() => { custodians = toggle(custodians, Number(v.value)); refilter(); }} />
              <span class="relative flex-1 truncate">{v.label}</span>
              <span class="num relative font-mono text-xs text-ink-3">{int(v.count)}</span>
            </label>
          {/each}
          {#if res.facets.custodian.length > 8}<button type="button" class="mt-1 text-xs text-accent underline" onclick={() => (showAll = !showAll)}>{showAll ? 'Show fewer' : `Show ${res.facets.custodian.length - 8} more`}</button>{/if}
        </fieldset>
        <fieldset class="mb-4">
          <legend class="u-section-h mt-0">Date</legend>
          <div class="flex h-14 items-end gap-px" role="group" aria-label="Months">
            {#each res.facets.month as m (m.value)}
              <button
                type="button"
                aria-pressed={months.includes(m.value)}
                aria-label="{m.label}: {m.count} documents"
                title="{m.label}: {m.count}"
                class="w-focus flex h-full flex-1 items-end rounded-xs {months.includes(m.value) ? 'bg-accent-soft' : ''}"
                onclick={() => { months = toggle(months, m.value); refilter(); }}
              ><span class="block w-full bg-chart-1" style="height: {Math.max(4, (m.count / monthMax) * 100)}%"></span></button>
            {/each}
          </div>
          <p class="mt-1 flex justify-between font-mono text-2xs text-ink-3"><span>{res.facets.month[0]?.label ?? ''}</span><span>{res.facets.month.at(-1)?.label ?? ''}</span></p>
        </fieldset>
        {#each [['Has attachment', res.facets.has_attachment, 'att'], ['Coding status', res.facets.coding_status, 'status'], ['Tags', res.facets.tags, 'tag']] as const as [legend, vals, kind] (kind)}
          <fieldset class="mb-4">
            <legend class="u-section-h mt-0">{legend}</legend>
            {#each vals as v (v.value)}
              {@const on = kind === 'att' ? hasAtt === (v.value === 'true') : kind === 'status' ? statuses.includes(v.value as 'uncoded') : tags.includes(v.value)}
              <label class="flex h-6 items-center gap-2">
                <input
                  type="checkbox"
                  checked={on}
                  onchange={() => {
                    if (kind === 'att') hasAtt = on ? null : v.value === 'true';
                    else if (kind === 'status') statuses = toggle(statuses, v.value as 'uncoded');
                    else tags = toggle(tags, v.value);
                    refilter();
                  }}
                />
                <span class="flex-1 truncate">{v.label}</span>
                <span class="num font-mono text-xs text-ink-3">{int(v.count)}</span>
              </label>
            {:else}
              <p class="text-xs text-ink-3">None</p>
            {/each}
          </fieldset>
        {/each}
      {/if}
    </aside>

    <section aria-label="Results" class="min-h-0 flex-1 overflow-auto">
      {#if error}
        <div class="p-5"><ErrorState message={error} onretry={run} /></div>
      {:else if loading && !res}
        <div aria-busy="true" class="flex flex-col">
          {#each { length: 8 } as _, i (i)}<div class="flex flex-col gap-2 border-b border-line px-5 py-3"><Skeleton width="45%" height={12} /><Skeleton width="30%" /><Skeleton width="90%" /></div>{/each}
        </div>
      {:else if !ran}
        <div class="mx-auto flex max-w-3xl flex-col gap-6 p-6">
          <section aria-labelledby="saved-h">
            <h2 id="saved-h" class="mb-2 text-sm font-semibold">Saved searches</h2>
            {#if savedError}<ErrorState message={savedError} onretry={loadSaved} />
            {:else if !saved}<div aria-busy="true" class="flex flex-col gap-2"><Skeleton /><Skeleton /><Skeleton /></div>
            {:else if saved.length === 0}<EmptyState compact message="No saved searches yet. Run a search, then save it to reuse it as a review batch." />
            {:else}
              <ul class="u-card divide-y divide-line">
                {#each saved as s (s.id)}
                  <li class="flex items-center gap-3 px-3 py-2">
                    <button type="button" class="min-w-0 flex-1 text-left" onclick={() => useSaved(s)}>
                      <span class="block font-medium">{s.name}</span>
                      <span class="block truncate font-mono text-xs text-ink-2">{s.q || '(all documents)'}</span>
                    </button>
                    <Button size="sm" onclick={() => reviewSaved(s)}>Review</Button>
                    <Button size="sm" variant="ghost" aria-label="Delete saved search {s.name}" onclick={() => deleteSaved(s)}>Delete</Button>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
          <section aria-labelledby="ex-h">
            <h2 id="ex-h" class="mb-2 text-sm font-semibold">Example queries</h2>
            <ul class="flex flex-col gap-1">
              {#each EXAMPLES as ex (ex)}
                <li><button type="button" class="rounded-sm font-mono text-sm text-accent underline underline-offset-2" onclick={() => { q = ex; void run(); }}>{ex}</button></li>
              {/each}
            </ul>
          </section>
        </div>
      {:else if res && res.hits.length === 0}
        <EmptyState message="No documents match.">
          {#snippet action()}{#if filtered}<Button onclick={clearFilters}>Clear filters</Button>{/if}{/snippet}
        </EmptyState>
      {:else if res}
        <ul role="list" aria-label="Search results" data-hits bind:this={listEl} class="flex flex-col {loading ? 'opacity-60' : ''}">
          {#each res.hits as h, i (h.doc_id)}
            <li
              data-i={i}
              aria-setsize={res.total}
              aria-posinset={i + 1}
              class="flex flex-col gap-1 border-b border-line px-5 py-3 {i === active ? 'w-row-current' : ''}"
            >
              <div class="flex items-baseline gap-3">
                <a href="/review?doc={h.doc_id}{q ? `&q=${encodeURIComponent(q)}` : ''}" class="min-w-0 flex-1 truncate font-semibold hover:underline" onclick={(e) => { e.preventDefault(); openHit(i); }}>{h.subject || '(no subject)'}</a>
                {#if sort === 'score'}<ScoreBar value={h.score} />{/if}
                <CodeChips codes={h.codes} />
                <span class="num font-mono text-xs text-ink-2">{date(h.date)}</span>
              </div>
              <p class="truncate text-xs text-ink-2">{who(h.from)} → {h.to.map(who).join(', ') || 'no recipients'}{h.kind === 'attachment' ? ' · attachment' : ''}</p>
              <p class="line-clamp-2 font-[family-name:var(--font-read)] text-sm leading-relaxed"><Marked text={h.snippet.text} highlights={h.snippet.highlights} /></p>
              <p class="text-xs text-ink-3">Family {h.family_count} · Thread {h.thread_count} · {h.dup_count} duplicate{h.dup_count === 1 ? '' : 's'}{h.is_inclusive ? ' · inclusive' : ''} · {h.custodians.join(', ')}</p>
            </li>
          {/each}
        </ul>
        <p class="px-5 py-3 text-xs text-ink-3"><Kbd>j</Kbd>/<Kbd>k</Kbd> move · <Kbd>o</Kbd> open in Review · <Kbd>s</Kbd> save search</p>
      {/if}
    </section>
  </div>
</div>

<Modal open={saveOpen} title="Save search" onclose={() => (saveOpen = false)}>
  <form id="save-form" onsubmit={saveSearch} class="flex flex-col gap-3">
    <Input label="Name" bind:value={saveName} error={saveErr} maxlength={120} />
    <p class="font-mono text-xs text-ink-2">{q || '(all documents)'}</p>
  </form>
  {#snippet footer()}
    <Button onclick={() => (saveOpen = false)}>Cancel</Button>
    <Button variant="primary" type="submit" form="save-form" loading={saving}>Save search</Button>
  {/snippet}
</Modal>
