<script lang="ts">
  import { api, ApiError, isAbort, unwrap } from '../lib/api/client';
  import type { Domain, Histogram as Hist, ItemDetail, ItemPage, Template } from '../lib/api/types';
  import Histogram from '../lib/charts/Histogram.svelte';
  import Banner from '../lib/components/Banner.svelte';
  import Button from '../lib/components/Button.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Input from '../lib/components/Input.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Select from '../lib/components/Select.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import SortHeader from '../lib/components/SortHeader.svelte';
  import Visual from '../lib/components/Visual.svelte';
  import { DOMAIN_LABEL, DOMAINS, fmtDate, fmtPct, fmtTheta, gradeLabel } from '../lib/format';
  import { RowNav } from '../lib/grid.svelte';
  import { session } from '../lib/session.svelte';
  import { dialogOpen, hasModifier, isTyping } from '../lib/shortcuts';
  import { toast } from '../lib/toast.svelte';

  const GRADES = [2, 3, 4, 5];
  let domains = $state<Domain[]>([]);
  let grades = $state<number[]>([]);
  let bMin = $state(-3);
  let bMax = $state(3);
  let q = $state('');
  let sort = $state<{ key: string; dir: 'asc' | 'desc' }>({ key: 'code', dir: 'asc' });
  let page = $state(1);
  const PAGE_SIZE = 50;

  let data = $state<ItemPage | null>(null);
  let hist = $state<Hist | null>(null);
  let loading = $state(true);
  let error = $state(false);
  let reloadTick = $state(0);

  $effect(() => {
    document.title = 'Item bank · Cairn';
  });

  // items: debounce + abort
  $effect(() => {
    const params = {
      domain: domains.length ? [...domains] : undefined,
      grade: grades.length ? [...grades] : undefined,
      b_min: bMin > -3 ? bMin : undefined,
      b_max: bMax < 3 ? bMax : undefined,
      q: q.trim() || undefined,
      sort: ((sort.dir === 'desc' ? '-' : '') + sort.key) as 'code',
      page,
      page_size: PAGE_SIZE,
    };
    void reloadTick;
    const ctrl = new AbortController();
    loading = true;
    error = false;
    const timer = setTimeout(async () => {
      try {
        data = await unwrap(api.GET('/api/v1/items', { params: { query: params }, signal: ctrl.signal }));
        loading = false;
      } catch (e) {
        if (isAbort(e)) return;
        if (!(e instanceof ApiError && e.status === 401)) error = true;
        loading = false;
      }
    }, 180);
    return () => {
      clearTimeout(timer);
      ctrl.abort();
    };
  });
  // histogram ignores b range on purpose
  $effect(() => {
    const params = { domain: domains.length ? [...domains] : undefined, grade: grades.length ? [...grades] : undefined };
    void reloadTick;
    const ctrl = new AbortController();
    const timer = setTimeout(async () => {
      try {
        hist = await unwrap(api.GET('/api/v1/items/histogram', { params: { query: params }, signal: ctrl.signal }));
      } catch {
        /* table error banner covers it */
      }
    }, 180);
    return () => {
      clearTimeout(timer);
      ctrl.abort();
    };
  });

  function resetPage() {
    page = 1;
  }
  function toggleDomain(d: Domain) {
    domains = domains.includes(d) ? domains.filter((x) => x !== d) : [...domains, d];
    resetPage();
  }
  function toggleGrade(g: number) {
    grades = grades.includes(g) ? grades.filter((x) => x !== g) : [...grades, g];
    resetPage();
  }
  function resetFilters() {
    domains = [];
    grades = [];
    bMin = -3;
    bMax = 3;
    q = '';
    page = 1;
  }
  function onsort(key: string) {
    sort = sort.key === key ? { key, dir: sort.dir === 'asc' ? 'desc' : 'asc' } : { key, dir: key === 'code' ? 'asc' : 'desc' };
    resetPage();
  }
  const items = $derived(data?.items ?? []);
  const totalPages = $derived(data ? Math.max(1, Math.ceil(data.total / data.page_size)) : 1);

  // preview drawer
  let previewId = $state<string | null>(null);
  let preview = $state<ItemDetail | null>(null);
  let previewErr = $state(false);
  async function openPreview(i: number) {
    const it = items[i];
    if (!it) return;
    previewId = it.id;
    preview = null;
    previewErr = false;
    try {
      const d = await unwrap(api.GET('/api/v1/items/{itemId}', { params: { path: { itemId: it.id } } }));
      if (previewId === it.id) preview = d;
    } catch {
      previewErr = true;
    }
  }
  const nav = new RowNav(() => items.length, (i) => void openPreview(i));

  // generate
  let genOpen = $state(false);
  let templates = $state<Template[] | null>(null);
  let templateId = $state('');
  let count = $state<number | null>(20);
  let genBusy = $state(false);
  let genErr = $state<string | null>(null);
  async function openGenerate() {
    if (!session.isAdmin) return;
    genOpen = true;
    genErr = null;
    if (!templates) {
      try {
        templates = (await unwrap(api.GET('/api/v1/item-templates'))).templates;
        templateId = templates[0]?.id ?? '';
      } catch {
        genErr = 'Could not load templates. Try again.';
      }
    }
  }
  const tmpl = $derived(templates?.find((t) => t.id === templateId) ?? null);
  async function generate() {
    genErr = null;
    if (!templateId) return;
    if (!count || count < 1 || count > 50) {
      genErr = 'Choose between 1 and 50 items.';
      return;
    }
    genBusy = true;
    try {
      const res = await unwrap(api.POST('/api/v1/item-templates/{templateId}/generate', { params: { path: { templateId } }, body: { count } }));
      genOpen = false;
      const dup = res.requested - res.created;
      toast(`Added ${res.created} items from ${res.template_name}. They have not been administered yet.${dup > 0 ? ` ${dup} duplicates were skipped.` : ''}`);
      templates = null;
      reloadTick++;
    } catch (e) {
      genErr = e instanceof ApiError && e.status === 403 ? 'Only admins can generate items.' : 'Could not generate items. Try again.';
    } finally {
      genBusy = false;
    }
  }

  let filtersEl: HTMLElement | undefined = $state();
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || isTyping(e) || hasModifier(e) || dialogOpen()) return;
    if (nav.enterFromPage(e)) return;
    if (e.key === 'f') {
      e.preventDefault();
      filtersEl?.querySelector<HTMLElement>('input, button')?.focus();
    }
  }
  const domainChip: Record<Domain, string> = {
    number_sense: 'Number sense',
    operations: 'Operations',
    fractions: 'Fractions',
    measurement: 'Measurement',
    ratio: 'Ratio',
  };
</script>

<svelte:window {onkeydown} />

<header class="mb-6 flex flex-wrap items-end justify-between gap-4">
  <div>
    <h1 class="font-display text-2xl font-extrabold">Item bank</h1>
    <p class="text-sm text-muted">{data ? `${data.total} items` : ' '} · generated from open templates</p>
  </div>
  <div class="flex flex-col items-end gap-1">
    <Button variant="primary" disabled={!session.isAdmin} aria-describedby={session.isAdmin ? undefined : 'gen-note'} onclick={openGenerate}><Icon name="plus" />Generate more</Button>
    {#if !session.isAdmin}<p id="gen-note" class="text-xs text-muted">Only admins can generate items.</p>{/if}
  </div>
</header>

<div class="grid gap-6 lg:grid-cols-[14rem_1fr]">
  <aside bind:this={filtersEl} aria-label="Filters" class="flex flex-col gap-6">
    <label class="relative block">
      <span class="sr-only">Search items</span>
      <Icon name="search" class="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-muted" />
      <input data-search type="search" bind:value={q} oninput={resetPage} placeholder="Search stem or ID" class="field h-9 w-full rounded-md border border-border-strong bg-surface pr-3 pl-9 text-sm" />
    </label>
    <fieldset>
      <legend class="eyebrow mb-2">Domain</legend>
      <div class="flex flex-col gap-1.5">
        {#each DOMAINS as d (d)}
          <label class="flex items-center gap-2 text-sm"><input type="checkbox" class="size-4 accent-accent" checked={domains.includes(d)} onchange={() => toggleDomain(d)} />{DOMAIN_LABEL[d]}</label>
        {/each}
      </div>
    </fieldset>
    <fieldset>
      <legend class="eyebrow mb-2">Grade</legend>
      <div class="flex flex-wrap gap-1.5">
        {#each GRADES as g (g)}
          {@const on = grades.includes(g)}
          <button type="button" aria-pressed={on} aria-label="Grade {g}" class="h-9 min-w-9 rounded-pill border px-3 text-sm font-semibold {on ? 'border-accent bg-accent text-on-accent' : 'border-border-strong bg-surface hover:border-accent'}" onclick={() => toggleGrade(g)}>{g}</button>
        {/each}
      </div>
    </fieldset>
    <fieldset>
      <legend class="eyebrow mb-2">Difficulty b</legend>
      <p class="mb-2 font-mono text-sm">{fmtTheta(bMin)} to {fmtTheta(bMax)}</p>
      <label class="block text-xs text-muted">Lowest b
        <input type="range" min="-3" max="3" step="0.25" bind:value={bMin} oninput={() => { if (bMin > bMax) bMax = bMin; resetPage(); }} aria-valuetext="b {fmtTheta(bMin)}" class="w-full accent-accent" />
      </label>
      <label class="mt-1 block text-xs text-muted">Highest b
        <input type="range" min="-3" max="3" step="0.25" bind:value={bMax} oninput={() => { if (bMax < bMin) bMin = bMax; resetPage(); }} aria-valuetext="b {fmtTheta(bMax)}" class="w-full accent-accent" />
      </label>
    </fieldset>
    <Button variant="ghost" size="sm" onclick={resetFilters}>Reset filters</Button>
  </aside>

  <div class="flex min-w-0 flex-col gap-4">
    <section class="card p-5" aria-labelledby="hist-h">
      <h2 id="hist-h" class="mb-2 text-sm font-semibold">Difficulty distribution</h2>
      {#if hist}
        <Histogram {hist} {bMin} {bMax} onbrush={(lo, hi) => { bMin = lo; bMax = hi; resetPage(); }} />
      {:else}
        <Skeleton class="h-36 w-full" />
      {/if}
    </section>

    {#if error}
      <Banner message="Could not load the item bank. Try again." onretry={() => reloadTick++} />
    {:else}
      <div class="card overflow-x-auto" aria-busy={loading}>
        <table role="grid" aria-rowcount={items.length + 1} aria-label="Items" class="w-full text-sm">
          <thead class="sticky top-0 bg-surface text-muted">
            <tr class="h-10 border-b border-border">
              <SortHeader label="ID" key="code" {sort} {onsort} />
              <th scope="col" class="px-3 text-left font-semibold">Stem</th>
              <th scope="col" class="px-3 text-left font-semibold">Domain</th>
              <th scope="col" class="px-3 text-left font-semibold">Grade</th>
              <SortHeader label="b" key="b" {sort} {onsort} align="right" />
              <SortHeader label="Administered" key="administered" {sort} {onsort} align="right" />
              <SortHeader label="p-value" key="p_value" {sort} {onsort} align="right" />
            </tr>
          </thead>
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <tbody bind:this={nav.container} onkeydown={nav.onkeydown}>
            {#if loading && !data}
              {#each Array(8) as _, i (i)}<tr class="h-11 border-b border-border"><td class="px-3" colspan="7"><Skeleton class="h-3 w-full" /></td></tr>{/each}
            {:else}
              {#each items as it, i (it.id)}
                <tr class="grid-row cursor-pointer {loading ? 'opacity-60' : ''}" data-row={i} data-active={nav.active === i} tabindex={nav.active === i ? 0 : -1} aria-rowindex={i + 2}
                  onfocus={() => (nav.active = i)} onclick={() => { nav.active = i; void openPreview(i); }}>
                  <td class="px-3 font-mono text-xs whitespace-nowrap">{it.code}</td>
                  <td class="max-w-80 truncate px-3">{it.stem}</td>
                  <td class="px-3 whitespace-nowrap">{domainChip[it.domain]}</td>
                  <td class="px-3 whitespace-nowrap num">{gradeLabel(it.grade_min)}–{gradeLabel(it.grade_max)}</td>
                  <td class="px-3 text-right font-mono num">{fmtTheta(it.b)}</td>
                  <td class="px-3 text-right num">{it.administered}</td>
                  <td class="px-3 text-right num">{it.p_value === null ? '–' : it.p_value.toFixed(2)}</td>
                </tr>
              {/each}
            {/if}
          </tbody>
        </table>
        {#if !loading && items.length === 0}
          <div class="flex flex-col items-center gap-3 p-10 text-center"><p>No items match these filters.</p><Button onclick={resetFilters}>Reset filters</Button></div>
        {/if}
        {#if data && data.total > data.page_size}
          <nav aria-label="Pages" class="flex items-center justify-end gap-3 border-t border-border px-4 py-2 text-sm">
            <span class="text-muted num">{(data.page - 1) * data.page_size + 1}–{Math.min(data.total, data.page * data.page_size)} of {data.total}</span>
            <Button size="sm" variant="ghost" disabled={page <= 1} onclick={() => (page = Math.max(1, page - 1))} aria-label="Previous page"><Icon name="chevron-left" /></Button>
            <Button size="sm" variant="ghost" disabled={page >= totalPages} onclick={() => (page = Math.min(totalPages, page + 1))} aria-label="Next page"><Icon name="chevron-right" /></Button>
          </nav>
        {/if}
      </div>
    {/if}
  </div>
</div>

{#if previewId}
  <Drawer title={preview ? `Item ${preview.code}` : 'Item preview'} onclose={() => { previewId = null; preview = null; }}>
    {#if previewErr}
      <p role="alert">Could not load this item. Try again.</p>
    {:else if !preview}
      <div class="flex flex-col gap-3" aria-busy="true"><Skeleton class="h-8 w-3/4" /><Skeleton class="h-24 w-full" /><Skeleton class="h-16 w-full" /></div>
    {:else}
      <div class="flex flex-col gap-5">
        <p class="font-display text-xl font-bold">{preview.stem}</p>
        {#if preview.visual}<Visual visual={preview.visual} size="sm" />{/if}
        <ol class="grid grid-cols-2 gap-2" aria-label="Choices">
          {#each preview.choices as c, i (i)}
            {@const key = i === preview.answer_index}
            <li class="flex items-center gap-2 rounded-md border px-3 py-2 {key ? 'border-success bg-tier-ontrack-bg' : 'border-border'}">
              <span class="flex size-6 items-center justify-center rounded-sm bg-bg-sunk text-xs font-bold">{i + 1}</span>
              <span class="font-display font-bold">{c}</span>
              {#if key}<span class="ml-auto inline-flex items-center gap-1 text-xs font-semibold text-tier-ontrack-fg"><Icon name="check" size={14} />Answer</span>{/if}
            </li>
          {/each}
        </ol>
        <dl class="grid grid-cols-2 gap-x-4 gap-y-3 text-sm">
          <div><dt class="text-xs text-muted">Difficulty b</dt><dd class="font-mono">{fmtTheta(preview.b)}</dd></div>
          <div><dt class="text-xs text-muted">Domain · grade</dt><dd>{DOMAIN_LABEL[preview.domain]} · {gradeLabel(preview.grade_min)}–{gradeLabel(preview.grade_max)}</dd></div>
          <div><dt class="text-xs text-muted">Administered</dt><dd class="num">{preview.administered} ({preview.correct} correct)</dd></div>
          <div><dt class="text-xs text-muted">p-value</dt><dd class="num">{fmtPct(preview.p_value)}</dd></div>
          <div class="col-span-2"><dt class="text-xs text-muted">Template</dt><dd>{preview.template_name} <span class="font-mono text-xs text-muted">{preview.template_id}</span></dd></div>
          <div class="col-span-2"><dt class="text-xs text-muted">Parameters</dt><dd class="font-mono text-xs">{Object.entries(preview.params).map(([k, v]) => `${k} = ${JSON.stringify(v)}`).join(', ')}</dd></div>
          <div class="col-span-2"><dt class="text-xs text-muted">Last administered</dt><dd>{fmtDate(preview.last_administered_at)}</dd></div>
        </dl>
      </div>
    {/if}
  </Drawer>
{/if}

{#if genOpen}
  <Modal title="Generate more items" onclose={() => (genOpen = false)}>
    <form id="gen-form" class="flex flex-col gap-4" onsubmit={(e) => { e.preventDefault(); void generate(); }} novalidate>
      {#if templates}
        <Select label="Template" bind:value={templateId} options={templates.map((t) => ({ value: t.id, label: `${t.name} (${DOMAIN_LABEL[t.domain]}, grades ${gradeLabel(t.grade_min)}–${gradeLabel(t.grade_max)})` }))} />
        {#if tmpl}
          <div class="rounded-md bg-surface-2 p-3 text-sm">
            <p>{tmpl.description}</p>
            <p class="mt-1 font-mono text-xs text-muted">{tmpl.difficulty_model}</p>
            <p class="mt-1 text-xs text-muted">{tmpl.item_count} items in the bank</p>
          </div>
        {/if}
        <Input label="How many" type="number" min="1" max="50" bind:value={count} help="1 to 50. Duplicates are skipped." />
      {:else if !genErr}
        <Skeleton class="h-24 w-full" />
      {/if}
      {#if genErr}<p class="text-sm text-danger" role="alert">{genErr}</p>{/if}
    </form>
    {#snippet footer()}
      <Button variant="ghost" onclick={() => (genOpen = false)}>Cancel</Button>
      <Button variant="primary" type="submit" form="gen-form" loading={genBusy} disabled={!templates}>Generate</Button>
    {/snippet}
  </Modal>
{/if}
