<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, reason } from '../lib/api/client';
  import type { Viewport } from '../lib/api/types';
  import type { Size } from '../lib/graph/view';
  import type { PublicGraph } from '../lib/api/types';
  import { router } from '../lib/router.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { Viewer } from '../lib/graph/viewer.svelte';
  import TopBar from '../lib/components/TopBar.svelte';
  import Button from '../lib/components/Button.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import GraphCanvas from '../lib/components/graph/GraphCanvas.svelte';
  import ExpressionRow from '../lib/components/graph/ExpressionRow.svelte';
  import ProfileChip from '../lib/components/ProfileChip.svelte';
  import LocalRows from '../lib/components/graph/LocalRows.svelte';

  // Public, read-only view of a shared graph. Pan/zoom/sliders are local; nothing is saved.
  let { slug }: { slug: string } = $props();

  let graph = $state<PublicGraph | null>(null);
  let viewer = $state<Viewer | null>(null);
  let loading = $state(true);
  let status = $state<number | null>(null);
  let listOpen = $state(true);
  let copying = $state(false);

  // the canvas may settle before the graph arrives: remember its view and replay it
  let last: [Viewport, Size] | null = null;
  function onsettle(v: Viewport, s: Size) {
    last = [v, s];
    viewer?.settle(v, s);
  }

  async function load() {
    loading = true;
    status = null;
    try {
      const g = await unwrap(api.GET('/api/public/graphs/{slug}', { params: { path: { slug } } }));
      graph = g;
      viewer?.dispose();
      viewer = new Viewer(g.state, slug, g.profile);
      if (last) viewer.settle(...last);
    } catch (e) {
      status = e instanceof ApiError ? e.status || 503 : 503;
    } finally {
      loading = false;
    }
  }
  async function makeCopy() {
    if (!graph) return;
    copying = true;
    try {
      const g = await unwrap(api.POST('/api/graphs', { body: { title: `Copy of ${graph.title}`.slice(0, 120), state: graph.state } }));
      toasts.success('Copied to your library');
      router.go(`/g/${g.id}`);
    } catch (e) {
      toasts.error(`Could not make a copy. ${reason(e)}`);
    } finally {
      copying = false;
    }
  }

  $effect(() => {
    page.title = graph?.title ?? 'Shared graph';
  });
  onMount(() => {
    void load();
    return () => {
      viewer?.dispose();
      page.title = null;
    };
  });
  const results = $derived(viewer?.results);
</script>

<div class="flex h-screen flex-col">
  <TopBar>
    {#snippet crumbs()}
      <h1 class="min-w-0 truncate text-[15px] font-semibold">{graph?.title ?? (status ? 'Shared graph' : 'Loading graph')}</h1>
    {/snippet}
    {#snippet actions()}
      {#if graph && session.status === 'signed-in'}
        <Button variant="primary" onclick={makeCopy} loading={copying}>Make a copy</Button>
      {:else if session.status === 'signed-out'}
        <a href="/sign-in?next={encodeURIComponent(`/s/${slug}`)}" class="u-btn u-btn-ghost h-8 px-3">Sign in</a>
      {/if}
    {/snippet}
  </TopBar>

  <main id="main" class="flex min-h-0 flex-1">
    {#if status === 404}
      <div class="flex-1">
        <ErrorState title="This link is not shared" message="The owner may have turned sharing off." onretry={() => router.go('/')} retryLabel="Go to Locus" />
      </div>
    {:else if status}
      <div class="flex-1">
        <ErrorState title="Could not load this graph" message="The server did not answer. Try again in a moment." onretry={load} retryLabel="Try again" />
      </div>
    {:else}
      {#if listOpen}
        <section class="flex w-[320px] shrink-0 flex-col border-r border-line bg-surface" aria-label="Expressions" aria-busy={loading ? 'true' : undefined}>
          <div class="flex h-[57px] shrink-0 items-center justify-between border-b border-line px-4">
            <h2 class="text-2xs font-semibold uppercase tracking-[.06em] text-ink-2">Expressions{#if viewer}<span class="num">&nbsp;·&nbsp;{viewer.state.expressions.length}</span>{/if}</h2>
            <Button size="sm" variant="ghost" onclick={() => (listOpen = false)} aria-expanded="true">Hide</Button>
          </div>
          {#if loading || !viewer}
            <div class="flex flex-col gap-4 p-4" aria-hidden="true">
              {#each [70, 50, 60] as w (w)}<Skeleton width="{w}%" height={12} />{/each}
            </div>
          {:else}
            <div class="min-h-0 flex-1 overflow-y-auto">
              {#if viewer.state.expressions.length === 0}
                <p class="p-4 text-sm text-ink-2" data-state="empty">This graph is empty.</p>
              {:else}
                <ol role="list" aria-label="Expression list, read-only">
                  {#each viewer.state.expressions as e, i (e.id)}
                    <ExpressionRow
                      expr={e}
                      index={i + 1}
                      result={results?.get(e.id)}
                      readonly
                      playing={viewer.player.playing(e.id)}
                      speed={viewer.player.speed(e.id)}
                      liveValue={viewer.player.value(e.id)}
                      ops={viewer.ops}
                    />
                  {/each}
                </ol>
              {/if}
              {#if viewer.explore}<LocalRows {viewer} />{/if}
            </div>
          {/if}
        </section>
      {/if}
      <div class="relative min-w-0 flex-1" aria-busy={loading ? 'true' : undefined}>
        {#if !listOpen}
          <div class="absolute left-3 top-12 z-10"><Button size="sm" onclick={() => (listOpen = true)} aria-expanded="false">Show expressions</Button></div>
        {/if}
        <GraphCanvas
          layers={viewer?.layers ?? []}
          home={graph?.state.viewport ?? { xmin: -10, xmax: 10, ymin: -6.25, ymax: 6.25 }}
          {onsettle}
          refetching={viewer?.loop.inflight ?? false}
          elapsedMs={viewer?.loop.result?.elapsed_ms ?? null}
          truncated={viewer?.loop.result?.truncated ?? false}
          description={viewer?.loop.result?.description ?? ''}
          grid={graph?.state.settings.grid ?? true}
          axisLabels={graph?.state.settings.axis_labels ?? true}
        >
          {#snippet banner()}
            {#if graph}
              <div class="flex flex-wrap items-start justify-center gap-2">
                <span class="rounded-full border border-line bg-surface px-3 py-1 text-xs text-ink-2 shadow-[var(--shadow-1)]" data-testid="readonly-chip">{graph.profile.mode === 'explore' ? 'The author’s rows are read-only. Your rows are not saved.' : 'Read-only. Your changes are not saved.'}</span>
                <ProfileChip profile={graph.profile} />
              </div>
            {/if}
          {/snippet}
          {#snippet center()}
            {#if loading}<span class="flex items-center gap-2 text-sm text-ink-2"><Spinner /> Loading graph</span>{/if}
          {/snippet}
        </GraphCanvas>
      </div>
    {/if}
  </main>
</div>
