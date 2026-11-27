<script lang="ts">
  // Segments: list with live counts, rule builder, live audience preview from POST /segments/preview.
  import { onMount } from 'svelte';
  import { ApiError, api, reason, unwrap } from '../lib/api/client';
  import type { Catalog, RuleGroup, Segment, SegmentPreview } from '../lib/api/types';
  import Badge from '../lib/components/Badge.svelte';
  import Button from '../lib/components/Button.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Input from '../lib/components/Input.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { int } from '../lib/format';
  import RuleBuilder from '../lib/journey/RuleBuilder.svelte';
  import { link, router } from '../lib/router.svelte';
  import { Resource } from '../lib/stores/resource.svelte';
  import { toasts } from '../lib/stores/toast.svelte';

  const list = new Resource<Segment[]>(() => unwrap(api.GET('/api/segments')));
  let catalog = $state<Catalog | null>(null);
  onMount(() => {
    void list.load().then(() => {
      const want = Number(router.query.get('id'));
      const s = list.data?.find((x) => x.id === want) ?? list.data?.[0];
      if (s) select(s);
    });
    void unwrap(api.GET('/api/catalog')).then((c) => (catalog = c)).catch(() => {});
  });

  let selectedId = $state<number | null>(null); // null + editing = new
  let editing = $state(false);
  let name = $state('');
  let description = $state('');
  let rules = $state<RuleGroup>({ combinator: 'and', conditions: [] });
  let fieldErrors = $state<Record<string, string[]>>({});
  let saving = $state(false);
  let ver = $state(0);

  function select(s: Segment) {
    selectedId = s.id;
    editing = true;
    name = s.name;
    description = s.description ?? '';
    rules = structuredClone($state.snapshot(s.rules) as RuleGroup);
    fieldErrors = {};
    ver++;
    router.setQuery({ id: String(s.id) });
    schedule(0);
  }
  function startNew() {
    selectedId = null;
    editing = true;
    name = '';
    description = '';
    rules = { combinator: 'and', conditions: [{ kind: 'attribute', attribute: catalog?.attributes[0]?.key ?? 'plan', operator: 'eq', value: 'pro' }] };
    fieldErrors = {};
    ver++;
    router.setQuery({ id: null });
    schedule(0);
  }

  // ---- live preview (debounced 150 ms, stale requests aborted) ----
  let preview = $state<SegmentPreview | null>(null);
  let previewErr = $state<string | null>(null);
  let counting = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let ctrl: AbortController | null = null;
  function schedule(delay = 150) {
    clearTimeout(timer);
    counting = true;
    timer = setTimeout(() => void runPreview(), delay);
  }
  async function runPreview() {
    ctrl?.abort();
    const c = new AbortController();
    ctrl = c;
    try {
      const p = await unwrap(api.POST('/api/segments/preview', { body: { rules: $state.snapshot(rules) as RuleGroup }, signal: c.signal }));
      if (c.signal.aborted) return;
      preview = p;
      previewErr = null;
      fieldErrors = {};
    } catch (e) {
      if (c.signal.aborted) return;
      previewErr = reason(e);
      if (e instanceof ApiError) fieldErrors = e.problem?.errors ?? {};
    } finally {
      if (ctrl === c) counting = false;
    }
  }

  async function save() {
    saving = true;
    const body = { name: name.trim(), description: description.trim() || null, rules: $state.snapshot(rules) as RuleGroup };
    try {
      const s = selectedId == null
        ? await unwrap(api.POST('/api/segments', { body }))
        : await unwrap(api.PUT('/api/segments/{id}', { params: { path: { id: selectedId } }, body }));
      toasts.success(selectedId == null ? 'Segment created' : 'Segment saved');
      await list.load();
      select(list.data?.find((x) => x.id === s.id) ?? s);
    } catch (e) {
      if (e instanceof ApiError) fieldErrors = e.problem?.errors ?? {};
      if (e instanceof ApiError && e.status === 409) fieldErrors = { ...fieldErrors, name: ['A segment with this name already exists.'] };
      toasts.error(`Not saved: ${reason(e)}`);
    } finally {
      saving = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === 'n') { e.preventDefault(); startNew(); }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-7xl flex-col gap-4 px-6 py-6">
  <div class="flex items-end gap-3">
    <div class="flex-1">
      <h1 class="text-xl font-[650]">Segments</h1>
      <p class="mt-1 text-ink-2">Rules that pick profiles. Journeys use them as entry rules.</p>
    </div>
    <Button variant="primary" aria-keyshortcuts="N" onclick={startNew}>New segment <Kbd>N</Kbd></Button>
  </div>

  {#if list.error}
    <ErrorState message="Could not load segments. {list.error}" onretry={() => list.load()} />
  {:else if list.data && list.data.length === 0 && !editing}
    <div class="u-card flex flex-col items-center px-6 pt-10">
      <h2 class="text-lg font-semibold">No segments yet</h2>
      <EmptyState compact message="A segment is a rule that picks profiles, like plan is pro and 3+ sessions in 7 days.">
        {#snippet action()}<Button variant="primary" onclick={startNew}>New segment</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="grid grid-cols-[240px_1fr_320px] items-start gap-4">
      <nav aria-label="Segments" class="u-card p-1" aria-busy={list.loading && !list.data ? 'true' : undefined}>
        {#if !list.data}
          <div class="flex flex-col gap-3 p-3">{#each [0, 1, 2, 3, 4] as i (i)}<Skeleton width="{80 - i * 8}%" />{/each}</div>
        {:else}
          <ul>
            {#each list.data as s (s.id)}
              <li>
                <a
                  href="/segments?id={s.id}"
                  onclick={(e) => { e.preventDefault(); select(s); }}
                  aria-current={selectedId === s.id ? 'true' : undefined}
                  class="flex items-baseline gap-2 rounded-sm px-2.5 py-2 hover:bg-surface-2 {selectedId === s.id ? 'bg-accent-soft text-accent-ink' : ''}"
                >
                  <span class="flex-1 truncate font-medium">{s.name}</span><span class="num text-xs text-ink-2">{int(s.profile_count)}</span>
                </a>
              </li>
            {/each}
          </ul>
        {/if}
      </nav>

      <section class="u-card flex flex-col gap-4 p-4" aria-label="Segment editor">
        {#if editing}
          <div class="grid grid-cols-2 gap-3">
            <Input label="Name" bind:value={name} error={fieldErrors.name?.join(' ') ?? null} placeholder="Engaged pro users" />
            <Input label="Description" bind:value={description} placeholder="Optional" />
          </div>
          <h2 class="u-section-h my-0">Rules</h2>
          {#key ver}
            <RuleBuilder idPrefix="seg" bind:rules {catalog} errors={fieldErrors} onchange={() => schedule()} />
          {/key}
          <div class="flex justify-end gap-2 border-t border-line pt-3">
            {#if selectedId != null}<a href="/journeys" onclick={link} class="mr-auto self-center text-xs text-ink-2 hover:underline">Used as an entry rule on the Journeys canvas</a>{/if}
            <Button variant="primary" loading={saving} onclick={save}>{selectedId == null ? 'Create segment' : 'Save segment'}</Button>
          </div>
        {:else}
          <p class="text-ink-2">Pick a segment on the left or create a new one.</p>
        {/if}
      </section>

      <section class="u-card flex flex-col gap-3 p-4" aria-label="Audience">
        <h2 class="u-section-h my-0">Audience</h2>
        <div role="status" aria-live="polite">
          {#if counting && !preview}
            <p class="flex items-center gap-2 text-ink-2"><Spinner /> Counting...</p>
          {:else if previewErr}
            <p class="text-danger-ink">Could not count this audience: {previewErr}</p>
          {:else if preview}
            <p class="flex items-baseline gap-2 {counting ? 'opacity-60' : ''}">
              <span class="num text-2xl font-semibold">{int(preview.count)}</span>
              <span class="text-ink-2">of <span class="num">{int(preview.total_profiles)}</span> profiles</span>
              {#if counting}<Spinner />{/if}
            </p>
            {#if preview.count === 0}<p class="text-ink-2">No profiles match. Loosen a rule.</p>{/if}
          {/if}
        </div>
        {#if preview && preview.sample.length}
          <table class="u-table">
            <caption class="sr-only">Sample of matching profiles</caption>
            <thead><tr><th scope="col">Name</th><th scope="col">Plan</th><th scope="col" class="text-right">Sessions 7d</th></tr></thead>
            <tbody>
              {#each preview.sample as p (p.id)}
                <tr><td><a href="/profiles/{p.id}" onclick={link} class="hover:underline">{p.name}</a></td><td>{#if p.plan}<Badge>{p.plan}</Badge>{/if}</td><td class="r num">{int(p.sessions_7d)}</td></tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </section>
    </div>
  {/if}
</div>
