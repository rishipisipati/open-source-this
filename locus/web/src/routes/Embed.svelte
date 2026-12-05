<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap } from '../lib/api/client';
  import type { Viewport } from '../lib/api/types';
  import type { Size } from '../lib/graph/view';
  import type { PublicGraph, ExpressionResult } from '../lib/api/types';
  import { router } from '../lib/router.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { Viewer } from '../lib/graph/viewer.svelte';
  import { fmtStep } from '../lib/graph/num';
  import Logo from '../lib/components/Logo.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import GraphCanvas from '../lib/components/graph/GraphCanvas.svelte';
  import ExpressionRow from '../lib/components/graph/ExpressionRow.svelte';
  import LocalRows from '../lib/components/graph/LocalRows.svelte';
  import ProfileChip from '../lib/components/ProfileChip.svelte';

  // Chrome-less shared view for iframes. No session, no storage writes, no top-window access.
  let { slug }: { slug: string } = $props();

  let graph = $state<PublicGraph | null>(null);
  let viewer = $state<Viewer | null>(null);
  let loading = $state(true);
  let failed = $state(false);
  let listOpen = $state(false);

  // ?theme=light|dark overrides prefers-color-scheme for this page only (not persisted)
  const forced = router.query.get('theme');
  if (forced === 'light' || forced === 'dark') document.documentElement.dataset.theme = forced;

  // the canvas may settle before the graph arrives: remember its view and replay it
  let last: [Viewport, Size] | null = null;
  function onsettle(v: Viewport, s: Size) {
    last = [v, s];
    viewer?.settle(v, s);
  }

  async function load() {
    loading = true;
    failed = false;
    try {
      graph = await unwrap(api.GET('/api/public/graphs/{slug}', { params: { path: { slug } } }));
      viewer = new Viewer(graph.state, slug, graph.profile);
      if (last) viewer.settle(...last);
    } catch {
      failed = true;
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    page.title = graph?.title ?? 'Embedded graph';
  });
  onMount(() => {
    void load();
    return () => viewer?.dispose();
  });

  const sliders = $derived.by(() => {
    if (!viewer) return [] as { id: string; r: ExpressionResult }[];
    const out: { id: string; r: ExpressionResult }[] = [];
    for (const e of viewer.state.expressions) {
      const r = viewer.results.get(e.id);
      if (r?.kind === 'variable' && r.slider) out.push({ id: e.id, r });
    }
    return out;
  });
</script>

<main id="main" class="relative h-screen w-full overflow-hidden bg-canvas" aria-label={graph?.title ?? 'Embedded graph'}>
  <h1 class="sr-only">{graph?.title ?? 'Embedded graph'}</h1>
  {#if failed}
    <div class="grid h-full place-items-center p-6 text-center" data-state="error">
      <div class="flex flex-col items-center gap-3">
        <p class="text-[15px] font-semibold" role="alert">This graph is not available</p>
        <a href="/" target="_blank" rel="noopener" class="flex items-center gap-1.5 text-2xs text-ink-2 hover:text-ink"><Logo size={14} wordmark={false} />Made with Locus</a>
      </div>
    </div>
  {:else}
    <GraphCanvas
      layers={viewer?.layers ?? []}
      home={graph?.state.viewport ?? { xmin: -10, xmax: 10, ymin: -6.25, ymax: 6.25 }}
      {onsettle}
      refetching={viewer?.loop.inflight ?? false}
      description={viewer?.loop.result?.description ?? ''}
      label={graph ? `Graph canvas: ${graph.title}` : 'Graph canvas'}
      chips={false}
      compact
      grid={graph?.state.settings.grid ?? true}
      axisLabels={graph?.state.settings.axis_labels ?? true}
    >
      {#snippet center()}
        {#if loading}<span class="flex items-center gap-2 text-sm text-ink-2"><Spinner /> Loading graph</span>
        {:else if viewer && viewer.state.expressions.length === 0}<span class="rounded-full bg-surface px-3 py-1 text-sm text-ink-2" data-state="empty">Empty graph</span>{/if}
      {/snippet}
      {#snippet corner()}
        <a href="/" target="_blank" rel="noopener" class="flex items-center gap-1.5 rounded-full bg-surface/90 px-2 py-1 text-2xs text-ink-2 hover:text-ink" data-testid="credit"><Logo size={14} wordmark={false} />Made with Locus</a>
      {/snippet}
      {#snippet bottomLeft()}
        {#if sliders.length && viewer}
          <ul class="flex flex-col gap-1.5" aria-label="Sliders">
            {#each sliders as { id, r } (id)}
              {@const s = r.slider!}
              {@const e = viewer.state.expressions.find((x) => x.id === id)}
              {@const b = e?.slider ?? s}
              {@const v = viewer.player.value(id) ?? s.value}
              <li class="flex items-center gap-2 rounded-full border border-line bg-surface/95 py-1 pl-3 pr-1 shadow-[var(--shadow-1)]">
                <span class="num w-[9ch] truncate text-xs">{s.name} = {fmtStep(v, b.step)}</span>
                <input
                  type="range"
                  class="w-28 accent-[var(--u-accent)]"
                  min={b.min}
                  max={b.max}
                  step={b.step}
                  value={v}
                  aria-label="Slider {s.name}"
                  aria-valuetext="{s.name} = {fmtStep(v, b.step)}"
                  oninput={(ev) => viewer?.ops.slider(id, s.name, Number(ev.currentTarget.value), false)}
                />
                <button type="button" class="grid h-6 w-6 place-items-center rounded-full border border-line-strong" aria-label="{viewer.player.playing(id) ? 'Pause' : 'Play'} {s.name}" aria-pressed={viewer.player.playing(id)} onclick={() => viewer?.ops.play(id, v)}>
                  {#if viewer.player.playing(id)}
                    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M2.5 1.5v7M7.5 1.5v7" stroke="currentColor" stroke-width="2" stroke-linecap="round" /></svg>
                  {:else}
                    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M3 1.5 8.5 5 3 8.5z" fill="currentColor" /></svg>
                  {/if}
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      {/snippet}
      {#snippet legend()}
        <div class="flex flex-col items-start gap-2">
          <div class="flex flex-wrap items-start gap-2">
            <button type="button" class="rounded-full border border-line bg-surface px-3 py-1 text-xs font-semibold text-ink-2 shadow-[var(--shadow-1)] hover:text-ink" aria-expanded={listOpen} aria-controls="embed-list" onclick={() => (listOpen = !listOpen)}>Expressions</button>
            <ProfileChip profile={graph?.profile} />
          </div>
          {#if listOpen && viewer}
            <div id="embed-list" class="max-h-[60vh] w-[300px] max-w-[calc(100vw-24px)] overflow-y-auto rounded-[10px] border border-line bg-surface shadow-[var(--shadow-2)]">
              <ol role="list" aria-label="Expression list, read-only">
                {#each viewer.state.expressions as e, i (e.id)}
                  <ExpressionRow expr={e} index={i + 1} result={viewer.results.get(e.id)} readonly playing={viewer.player.playing(e.id)} liveValue={viewer.player.value(e.id)} ops={viewer.ops} />
                {/each}
              </ol>
              {#if viewer.explore}<LocalRows {viewer} />{/if}
            </div>
          {/if}
        </div>
      {/snippet}
    </GraphCanvas>
  {/if}
</main>
