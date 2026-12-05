<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError, reason } from '../lib/api/client';
  import type { EvaluateResponse, Expression, Graph, Version, VersionSummary, Viewport } from '../lib/api/types';
  import { router, link } from '../lib/router.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { EvalLoop } from '../lib/graph/loop.svelte';
  import { buildLayers, evalRequest, evaluate, resultsById } from '../lib/graph/engine';
  import { diffExpressions } from '../lib/graph/diff';
  import type { Size } from '../lib/graph/view';
  import { date, time } from '../lib/format';
  import TopBar from '../lib/components/TopBar.svelte';
  import Button from '../lib/components/Button.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import GraphCanvas from '../lib/components/graph/GraphCanvas.svelte';

  let { id }: { id: string } = $props();
  const gid = $derived(Number(id));

  let current = $state<Graph | null>(null);
  let versions = $state<VersionSummary[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let selectedSeq = $state<number | null>(null);
  let version = $state<Version | null>(null);
  let versionLoading = $state(false);
  let mode = $state<'overlay' | 'side' | 'only'>('overlay');

  async function load() {
    loading = true;
    error = null;
    try {
      const [g, vs] = await Promise.all([
        unwrap(api.GET('/api/graphs/{id}', { params: { path: { id: gid } } })),
        unwrap(api.GET('/api/graphs/{id}/versions', { params: { path: { id: gid } } })),
      ]);
      current = g;
      versions = vs;
      const want = Number(router.query.get('v'));
      const first = vs.find((v) => v.seq === want) ?? vs[0];
      if (first) void select(first.seq, false);
    } catch (e) {
      error = reason(e);
    } finally {
      loading = false;
    }
  }

  let vseq = 0;
  async function select(seq: number, focus = true) {
    selectedSeq = seq;
    router.setQuery({ v: String(seq) });
    if (focus) {
      await tick();
      document.getElementById(`ver-${seq}`)?.focus();
    }
    const my = ++vseq;
    versionLoading = true;
    try {
      const v = await unwrap(api.GET('/api/graphs/{id}/versions/{seq}', { params: { path: { id: gid, seq } } }));
      if (my === vseq) version = v;
    } catch (e) {
      if (my === vseq) toasts.error(`Could not load version ${seq}. ${reason(e)}`);
    } finally {
      if (my === vseq) versionLoading = false;
    }
  }

  // ------------------------------------------------------------------ overlay geometry: version first, then current
  type Req = { v: Expression[]; c: Expression[]; view: Viewport; size: Size; vdeg: boolean; cdeg: boolean };
  const loop = new EvalLoop<Req, { v: EvaluateResponse; c: EvaluateResponse }>(async (r) => {
    const v = await evaluate(evalRequest(r.v, r.view, r.size, r.vdeg));
    const c = await evaluate(evalRequest(r.c, r.view, r.size, r.cdeg));
    return { v, c };
  });
  let lastView: Viewport | null = null;
  let lastSize: Size | null = null;
  let view = $state<Viewport | null>(null);
  function request() {
    if (!version || !current || !lastView || !lastSize) return;
    loop.request(
      {
        v: version.state.expressions,
        c: current.state.expressions,
        view: lastView,
        size: lastSize,
        vdeg: version.state.settings.degrees ?? false,
        cdeg: current.state.settings.degrees ?? false,
      },
      true,
    );
  }
  function onsettle(v: Viewport, s: Size) {
    lastView = v;
    lastSize = s;
    request();
  }
  $effect(() => {
    void version;
    void current;
    request();
  });

  const vLayers = $derived(version && loop.result ? buildLayers(version.state.expressions, resultsById(loop.result.v, version.state.expressions)) : []);
  const cLayers = $derived(current && loop.result ? buildLayers(current.state.expressions, resultsById(loop.result.c, current.state.expressions)) : []);
  const diff = $derived(version && current ? diffExpressions(version.state.expressions, current.state.expressions) : []);
  const home = $derived(current?.state.viewport ?? { xmin: -10, xmax: 10, ymin: -6.25, ymax: 6.25 });

  // ------------------------------------------------------------------ grouping, rename, restore
  const groups = $derived.by(() => {
    const out: { day: string; items: VersionSummary[] }[] = [];
    for (const v of versions) {
      const d = date(v.created_at);
      const last = out[out.length - 1];
      if (last && last.day === d) last.items.push(v);
      else out.push({ day: d, items: [v] });
    }
    return out;
  });
  const label = (v: VersionSummary) => v.label ?? (v.kind === 'auto' ? 'Auto checkpoint' : `Snapshot ${v.seq}`);

  let editing = $state<number | null>(null);
  let draft = $state('');
  async function startRename(v: VersionSummary) {
    editing = v.seq;
    draft = v.label ?? '';
    await tick();
    document.getElementById(`ver-edit-${v.seq}`)?.focus();
  }
  async function commitRename(v: VersionSummary) {
    const t = draft.trim();
    editing = null;
    if ((t || null) === v.label) return;
    try {
      const r = await unwrap(api.PATCH('/api/graphs/{id}/versions/{seq}', { params: { path: { id: gid, seq: v.seq } }, body: { label: t || null } }));
      versions = versions.map((x) => (x.seq === v.seq ? r : x));
      toasts.success('Snapshot renamed');
    } catch (e) {
      toasts.error(`Could not rename. ${reason(e)}`);
    }
    void tick().then(() => document.getElementById(`ver-${v.seq}`)?.focus());
  }

  let confirming = $state(false);
  let restoring = $state(false);
  async function restore() {
    if (!current || selectedSeq == null) return;
    restoring = true;
    const seq = selectedSeq;
    try {
      const r = await unwrap(
        api.POST('/api/graphs/{id}/versions/{seq}/restore', { params: { path: { id: gid, seq } }, body: { base_revision: current.revision } }),
      );
      current = r.graph;
      confirming = false;
      versions = await unwrap(api.GET('/api/graphs/{id}/versions', { params: { path: { id: gid } } }));
      toasts.success('Version restored', { label: 'Open graph', run: () => router.go(`/g/${gid}`) });
    } catch (e) {
      confirming = false;
      if (e instanceof ApiError && e.status === 409) {
        toasts.error('The graph changed elsewhere. Loaded the latest copy; try again.');
        current = await unwrap(api.GET('/api/graphs/{id}', { params: { path: { id: gid } } })).catch(() => current);
      } else toasts.error(`Could not restore. ${reason(e)}`);
    } finally {
      restoring = false;
    }
  }

  const MODES = ['overlay', 'side', 'only'] as const;
  function listKey(e: KeyboardEvent, v: VersionSummary) {
    const i = versions.findIndex((x) => x.seq === v.seq);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const n = versions[i + (e.key === 'ArrowDown' ? 1 : -1)];
      if (n) void select(n.seq);
    } else if (e.key === 'Home' || e.key === 'End') {
      e.preventDefault();
      const n = e.key === 'Home' ? versions[0] : versions[versions.length - 1];
      if (n) void select(n.seq);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      confirming = true;
    } else if (e.key === 'F2') {
      e.preventDefault();
      void startRename(v);
    }
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      router.go(`/g/${gid}`);
    } else if (e.key === 'o' || e.key === 'O') {
      e.preventDefault();
      mode = MODES[(MODES.indexOf(mode) + 1) % MODES.length]!;
    }
  }

  $effect(() => {
    page.title = current ? `History · ${current.title}` : 'History';
  });
  onMount(() => {
    void load();
    return () => {
      loop.dispose();
      page.title = null;
    };
  });
</script>

<svelte:window {onkeydown} />

{#snippet preview(layers: typeof cLayers, ghosts: typeof cLayers, aria: string, legendText: string | null)}
  <GraphCanvas
    {layers}
    {ghosts}
    {home}
    bind:view
    {onsettle}
    refetching={loop.inflight || versionLoading}
    label={aria}
    showDescription={false}
    compact
  >
    {#snippet legend()}
      {#if legendText}
        <span class="pill">{legendText}</span>
      {:else}
        <span class="flex flex-wrap gap-1.5">
          <span class="pill"><svg width="18" height="6" aria-hidden="true"><path d="M1 3h16" stroke="var(--u-ink-2)" stroke-width="2.5" stroke-linecap="round" /></svg>Current</span>
          <span class="pill"><svg width="18" height="6" aria-hidden="true"><path d="M1 3h16" stroke="var(--u-ink-2)" stroke-width="2" stroke-dasharray="0.1 4" stroke-linecap="round" opacity=".6" /></svg>Version {selectedSeq}</span>
        </span>
      {/if}
    {/snippet}
  </GraphCanvas>
{/snippet}

<div class="flex h-screen flex-col">
  <TopBar>
    {#snippet crumbs()}
      <a href="/" onclick={link} class="shrink-0 rounded-sm text-ink-2 hover:text-ink">Library /</a>
      <a href="/g/{gid}" onclick={link} class="min-w-0 truncate rounded-sm text-ink-2 hover:text-ink">{current?.title ?? 'Graph'} /</a>
      <span class="shrink-0 font-semibold">History</span>
    {/snippet}
    {#snippet actions()}
      <Button onclick={() => router.go(`/g/${gid}`)}>Back to graph</Button>
    {/snippet}
  </TopBar>

  <main id="main" class="flex min-h-0 flex-1">
    <h1 class="sr-only">History of {current?.title ?? 'this graph'}</h1>
    {#if error}
      <div class="flex-1">
        <ErrorState title="Could not load history" message="Try again, or go back to the graph." onretry={load} retryLabel="Try again">
          {#snippet actions()}<Button onclick={() => router.go(`/g/${gid}`)}>Back to graph</Button>{/snippet}
        </ErrorState>
      </div>
    {:else if !loading && versions.length === 0}
      <div class="flex-1">
        <EmptyState title="No versions yet" message="Press Ctrl S in the workspace to save a snapshot. Locus also saves a checkpoint when you pause.">
          {#snippet action()}<Button variant="primary" onclick={() => router.go(`/g/${gid}`)}>Back to graph</Button>{/snippet}
        </EmptyState>
      </div>
    {:else}
      <section class="flex w-[320px] shrink-0 flex-col border-r border-line bg-surface" aria-label="Versions" aria-busy={loading ? 'true' : undefined}>
        <div class="flex h-[57px] shrink-0 items-center justify-between border-b border-line px-4">
          <h2 class="text-2xs font-semibold uppercase tracking-[.06em] text-ink-2">Versions<span class="num">&nbsp;·&nbsp;{versions.length}</span></h2>
          <span class="text-xs text-ink-3">F2 renames</span>
        </div>
        {#if loading}
          <div class="flex flex-col gap-4 p-4" aria-hidden="true">
            {#each [60, 45, 70, 50, 65] as w (w)}<div class="flex flex-col gap-2"><Skeleton width="{w}%" height={12} /><Skeleton width="30%" height={10} /></div>{/each}
          </div>
        {:else}
          <div role="listbox" aria-label="Versions, newest first" class="min-h-0 flex-1 overflow-y-auto pb-3" tabindex="-1">
            {#each groups as g (g.day)}
              <div role="group" aria-label={g.day}>
                <p class="num px-4 pb-1 pt-3 text-2xs font-semibold uppercase tracking-[.06em] text-ink-3" aria-hidden="true">{g.day}</p>
                {#each g.items as v (v.seq)}
                  <div
                    id="ver-{v.seq}"
                    role="option"
                    aria-selected={selectedSeq === v.seq}
                    tabindex={selectedSeq === v.seq || (selectedSeq == null && v === versions[0]) ? 0 : -1}
                    class="ver mx-2 flex min-h-14 cursor-pointer flex-col justify-center gap-1 rounded-md px-3 py-2 {selectedSeq === v.seq ? 'bg-accent-soft' : 'hover:bg-surface-2'}"
                    onclick={() => select(v.seq)}
                    onkeydown={(e) => listKey(e, v)}
                    data-testid="version-item"
                  >
                    <span class="flex items-center gap-2">
                      <Badge tone={v.kind === 'manual' ? 'accent' : 'neutral'}>{v.kind === 'manual' ? 'Snapshot' : 'Auto'}</Badge>
                      {#if editing === v.seq}
                        <input
                          id="ver-edit-{v.seq}"
                          class="u-input h-7 min-w-0 flex-1 text-sm"
                          bind:value={draft}
                          maxlength="80"
                          aria-label="Snapshot name"
                          onclick={(e) => e.stopPropagation()}
                          onkeydown={(e) => {
                            e.stopPropagation();
                            if (e.key === 'Enter') void commitRename(v);
                            else if (e.key === 'Escape') {
                              editing = null;
                              document.getElementById(`ver-${v.seq}`)?.focus();
                            }
                          }}
                          onblur={() => editing === v.seq && commitRename(v)}
                        />
                      {:else}
                        <span class="min-w-0 truncate text-sm font-medium" ondblclick={() => startRename(v)} role="presentation">{label(v)}</span>
                      {/if}
                    </span>
                    <span class="num flex gap-2 text-xs text-ink-3"><span>v{v.seq}</span><span>{time(v.created_at)}</span><span>{v.expression_count} expr</span></span>
                  </div>
                {/each}
              </div>
            {/each}
          </div>
        {/if}
      </section>

      <section class="relative flex min-w-0 flex-1 flex-col" aria-label="Version {selectedSeq ?? ''} compared with current">
        <div class="flex h-[57px] shrink-0 items-center justify-between gap-3 border-b border-line bg-surface px-4">
          <Segmented
            label="Preview mode"
            size="sm"
            bind:value={mode}
            options={[
              { value: 'overlay', label: 'Overlay' },
              { value: 'side', label: 'Side by side' },
              { value: 'only', label: 'Only this version' },
            ]}
          />
          <Button variant="primary" disabled={selectedSeq == null || !version} onclick={() => (confirming = true)}>Restore this version</Button>
        </div>
        <div class="relative flex min-h-0 flex-1" aria-busy={loading || (versionLoading && !version) ? 'true' : undefined}>
          {#if loading || (!version && versionLoading)}
            <div class="grid flex-1 place-items-center bg-canvas"><span class="flex items-center gap-2 text-sm text-ink-2"><Spinner /> Loading preview</span></div>
          {:else if mode === 'overlay'}
            <div class="min-w-0 flex-1" data-testid="history-preview">{@render preview(cLayers, vLayers, `Version ${selectedSeq} compared with current`, null)}</div>
          {:else if mode === 'only'}
            <div class="min-w-0 flex-1" data-testid="history-preview">{@render preview(vLayers, [], `Version ${selectedSeq}`, `Version ${selectedSeq}`)}</div>
          {:else}
            <div class="min-w-0 flex-1 border-r border-line" data-testid="history-preview">{@render preview(vLayers, [], `Version ${selectedSeq}`, `Version ${selectedSeq}`)}</div>
            <div class="min-w-0 flex-1">{@render preview(cLayers, [], 'Current graph', 'Current')}</div>
          {/if}
        </div>
      </section>

      <aside class="hidden w-[300px] shrink-0 flex-col border-l border-line bg-surface min-[1200px]:flex" aria-labelledby="diff-h">
        <div class="flex h-[57px] shrink-0 items-center border-b border-line px-4">
          <h2 id="diff-h" class="text-2xs font-semibold uppercase tracking-[.06em] text-ink-2">Changes since version {selectedSeq ?? ''}</h2>
        </div>
        <ul class="flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto p-3" data-testid="diff">
          {#if version && diff.length === 0}
            <li class="text-sm text-ink-2">No differences: this version matches the current graph.</li>
          {/if}
          {#each diff as d (d.op + d.id)}
            {#if d.op === 'add'}
              <li class="num rounded-sm bg-ok-soft px-2 py-1.5 text-xs text-ok-ink"><span aria-hidden="true">+&nbsp;</span><span class="sr-only">Added:&nbsp;</span>{d.text}</li>
            {:else if d.op === 'remove'}
              <li class="num rounded-sm bg-danger-soft px-2 py-1.5 text-xs text-danger-ink"><span aria-hidden="true">-&nbsp;</span><span class="sr-only">Removed:&nbsp;</span>{d.text}</li>
            {:else}
              <li class="num rounded-sm bg-surface-2 px-2 py-1.5 text-xs">
                <span aria-hidden="true">~&nbsp;</span><span class="sr-only">Changed:&nbsp;</span><span class="text-danger-ink line-through">{d.before}</span>
                <span class="block pl-3 text-ok-ink">{d.after}</span>
              </li>
            {/if}
          {/each}
        </ul>
      </aside>
    {/if}
  </main>
</div>

<ConfirmDialog
  open={confirming}
  title="Restore version {selectedSeq}?"
  message="Your current graph is saved as a snapshot first, so you can undo this."
  confirmLabel="Restore"
  busy={restoring}
  onconfirm={restore}
  oncancel={() => (confirming = false)}
/>

<style>
  .ver:focus-visible {
    outline: 2px solid var(--u-focus);
    outline-offset: -2px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 10px;
    border-radius: 13px;
    background: var(--u-surface);
    border: 1px solid var(--u-line);
    font-size: 12px;
    color: var(--u-ink-2);
  }
</style>
