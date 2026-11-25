<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, reason } from '../lib/api/client';
  import type { Job, Production, ProductionPreview, ProductionSource, SavedSearch } from '../lib/api/types';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { bytes } from '../lib/coding';
  import { dateTime, int } from '../lib/format';
  import Table from '../lib/components/Table.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Arithmetic, { type Line } from '../lib/components/Arithmetic.svelte';
  import JobProgress from '../lib/components/JobProgress.svelte';

  // Productions: preview the arithmetic (server-computed), build as a job, download the immutable zip.
  let list = $state<Production[] | null>(null);
  let listErr = $state<string | null>(null);
  let saved = $state<SavedSearch[]>([]);
  let name = $state('');
  let source = $state('');
  let tag = $state('');
  let prefix = $state('WIN');
  let start = $state('1');
  let preview = $state<ProductionPreview | null>(null);
  let previewErr = $state<string | null>(null);
  let previewing = $state(false);
  let building = $state<{ production: Production; job: Job } | null>(null);
  let buildErr = $state<string | null>(null);
  let submitting = $state(false);
  let nameEl: HTMLInputElement | null = $state(null);
  let seq = 0;

  async function loadList() {
    listErr = null;
    try {
      list = await unwrap(api.GET('/api/productions'));
    } catch (e) {
      listErr = reason(e);
    }
  }
  onMount(() => {
    void loadList();
    unwrap(api.GET('/api/saved-searches'))
      .then((s) => {
        saved = s;
        if (!source && s[0]) source = `s:${s[0].id}`;
      })
      .catch(() => {});
  });

  function src(): ProductionSource | null {
    if (source.startsWith('s:')) return { kind: 'saved_search', saved_search_id: Number(source.slice(2)) };
    if (source === 'tag' && tag.trim()) return { kind: 'tag', tag: tag.trim() };
    return null;
  }
  const validPrefix = $derived(/^[A-Z]{2,10}$/.test(prefix));
  const startNum = $derived(/^\d{1,6}$/.test(start) ? Number(start) : NaN);

  async function runPreview() {
    const s = src();
    if (!s || !validPrefix || !(startNum >= 1)) {
      preview = null;
      return;
    }
    const my = ++seq;
    previewing = true;
    previewErr = null;
    try {
      const p = await unwrap(api.POST('/api/productions/preview', { body: { source: s, bates_prefix: prefix, start_number: startNum } }));
      if (my === seq) preview = p;
    } catch (e) {
      if (my === seq) previewErr = reason(e);
    } finally {
      if (my === seq) previewing = false;
    }
  }
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void source;
    void tag;
    void prefix;
    void start;
    clearTimeout(timer);
    timer = setTimeout(() => void runPreview(), 250);
    return () => clearTimeout(timer);
  });

  async function build(e: SubmitEvent) {
    e.preventDefault();
    const s = src();
    if (!s || !name.trim() || !preview) return;
    submitting = true;
    buildErr = null;
    try {
      building = await unwrap(api.POST('/api/productions', { body: { name: name.trim(), source: s, bates_prefix: prefix, start_number: startNum } }));
      void loadList();
    } catch (err) {
      buildErr = reason(err);
    } finally {
      submitting = false;
    }
  }
  function built(j: Job) {
    void loadList();
    if (j.status === 'succeeded') toasts.success(`Built production “${building?.production.name}”`);
  }

  const lines = $derived<Line[]>(
    (preview?.lines ?? []).map((l) => ({ op: l.op, label: l.label, value: int(l.value), explanation: l.explanation })),
  );
  const done = $derived(building ? list?.find((p) => p.id === building?.production.id) : undefined);

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'n' && !isTyping(e) && !e.metaKey && !e.ctrlKey && !document.querySelector('[aria-modal="true"]')) {
      e.preventDefault();
      nameEl?.focus();
    }
  }
  const cols = [
    { key: 'name', label: 'Name', sortable: true },
    { key: 'bates_begin', label: 'Bates range' },
    { key: 'doc_count', label: 'Documents', align: 'right' as const, sortable: true },
    { key: 'status', label: 'Status' },
    { key: 'built_at', label: 'Built' },
    { key: 'zip_bytes', label: 'Download' },
  ];
</script>

<svelte:window {onkeydown} />

<div class="grid min-h-0 flex-1 grid-cols-[1fr_440px] gap-6 overflow-auto px-6 py-4">
  <section aria-labelledby="prod-h" class="min-w-0">
    <h1 id="prod-h" class="mb-3 text-lg font-semibold">Productions</h1>
    {#if listErr}
      <ErrorState message={listErr} onretry={loadList} />
    {:else if list && list.length === 0}
      <EmptyState message="No productions yet. Build one from a saved search or a tag." />
    {:else}
      <div aria-busy={!list}>
        <Table caption="Productions" columns={cols} rows={list ?? []} key={(p) => p.id} loading={!list}>
          {#snippet row(p)}
            <td class="font-medium">{p.name}</td>
            <td class="num font-mono text-xs">{p.bates_begin && p.bates_end ? `${p.bates_begin}–${p.bates_end}` : 'n/a'}</td>
            <td class="r num font-mono">{int(p.doc_count)}</td>
            <td>
              {#if p.status === 'complete'}<span class="text-xs text-ink-2" title="Immutable since {dateTime(p.built_at)}">Complete · immutable</span>
              {:else if p.status === 'building'}<span class="text-xs text-ink-2">Building</span>
              {:else}<span class="text-xs text-danger-ink">Failed</span>{/if}
            </td>
            <td class="num font-mono text-xs text-ink-2">{p.built_at ? dateTime(p.built_at) : 'n/a'}</td>
            <td>{#if p.status === 'complete'}<a class="text-sm text-accent underline" href="/api/productions/{p.id}/download" download>Download zip ({bytes(p.zip_bytes)})</a>{/if}</td>
          {/snippet}
        </Table>
      </div>
    {/if}
  </section>

  <section aria-labelledby="new-h" class="flex flex-col gap-3">
    <h2 id="new-h" class="text-base font-semibold">New production</h2>
    <form class="u-card flex flex-col gap-3 p-4" onsubmit={build}>
      <Input label="Name" bind:value={name} bind:el={nameEl} placeholder="Second production" maxlength={120} aria-keyshortcuts="n" />
      <Select
        label="Source"
        bind:value={source}
        options={[...saved.map((s) => ({ value: `s:${s.id}`, label: `Saved search: ${s.name}` })), { value: 'tag', label: 'Documents with a tag' }]}
      />
      {#if source === 'tag'}<Input label="Tag" bind:value={tag} placeholder="produce-2" />{/if}
      <div class="grid grid-cols-2 gap-3">
        <Input label="Bates prefix" bind:value={prefix} error={validPrefix ? null : '2 to 10 capital letters'} maxlength={10} />
        <Input label="Start number" bind:value={start} numeric inputmode="numeric" error={startNum >= 1 ? null : 'A number from 1'} />
      </div>
      {#if previewErr}
        <ErrorState compact message={previewErr} onretry={runPreview} />
      {:else if previewing && !preview}
        <div class="u-card flex flex-col gap-2 p-4" aria-busy="true">{#each { length: 5 } as _, i (i)}<Skeleton />{/each}</div>
      {:else if preview}
        {#if preview.to_produce === 0}
          <EmptyState compact message="Nothing to produce from this source." />
        {:else}
          <Arithmetic title="What will be produced" {lines} />
          <p class="font-mono text-sm">Bates {preview.bates_begin} → {preview.bates_end}</p>
        {/if}
      {/if}
      {#if buildErr}<ErrorState compact message={buildErr} onretry={() => buildErr = null} />{/if}
      <Button type="submit" variant="primary" loading={submitting} disabled={!preview || preview.to_produce === 0 || !name.trim() || !!building && done?.status !== 'complete'}>
        Build production{preview ? ` (${int(preview.to_produce)} documents)` : ''}
      </Button>
      <p class="text-xs text-ink-3">A production is immutable once built. Privileged documents go to privilege_log.csv.</p>
    </form>
    {#if building}
      <div class="u-card flex flex-col gap-2 p-4" aria-live="polite">
        <h3 class="text-sm font-semibold">{building.production.name}</h3>
        <JobProgress jobId={building.job.id} label="Building production" ondone={built} />
        {#if done?.status === 'complete'}
          <a class="u-btn u-btn-primary h-8 px-3" href="/api/productions/{done.id}/download" download>Download zip ({bytes(done.zip_bytes)})</a>
          <p class="text-xs text-ink-3">Immutable since {dateTime(done.built_at)}.</p>
        {/if}
      </div>
    {/if}
  </section>
</div>
