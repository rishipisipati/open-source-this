<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api, unwrap, ApiError, reason } from '../lib/api/client';
  import type { EvaluateRequest, EvaluateResponse, Expression, ExpressionResult, Viewport } from '../lib/api/types';
  import { router, link } from '../lib/router.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { GraphDoc } from '../lib/graph/doc.svelte';
  import { EvalLoop } from '../lib/graph/loop.svelte';
  import { Player } from '../lib/graph/player.svelte';
  import { buildLayers, evalRequest, evaluate, resultsById } from '../lib/graph/engine';
  import { newId, nextColor, nextTableNames } from '../lib/graph/ids';
  import { fmtStep } from '../lib/graph/num';
  import type { Size } from '../lib/graph/view';
  import { relative } from '../lib/format';
  import TopBar from '../lib/components/TopBar.svelte';
  import Button from '../lib/components/Button.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Input from '../lib/components/Input.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import ShareModal from '../lib/components/ShareModal.svelte';
  import CommandPalette, { type Command } from '../lib/components/CommandPalette.svelte';
  import GraphCanvas from '../lib/components/graph/GraphCanvas.svelte';
  import ExpressionRow, { type RowOps } from '../lib/components/graph/ExpressionRow.svelte';

  let { id }: { id: string } = $props();
  const gid = $derived(Number(id));

  // ------------------------------------------------------------------ load
  let doc = $state<GraphDoc | null>(null);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let activeId = $state<string | null>(null);

  async function load() {
    loading = true;
    loadError = null;
    try {
      if (!Number.isInteger(gid) || gid < 1) throw new ApiError(404, null, 'Not found');
      const g = await unwrap(api.GET('/api/graphs/{id}', { params: { path: { id: gid } } }));
      doc?.dispose();
      const d = new GraphDoc(g);
      if (d.state.expressions.length === 0) d.state.expressions.push({ id: newId(), text: '', color: 1 });
      doc = d;
      activeId = d.state.expressions[0]?.id ?? null;
      if (d.state.expressions.length === 1 && !d.state.expressions[0]?.text) void focusRow(d.state.expressions[0]!.id);
    } catch (e) {
      loadError = reason(e);
    } finally {
      loading = false;
    }
  }

  // ------------------------------------------------------------------ evaluate loop
  const player = new Player();
  let lastView: Viewport | null = null;
  let lastSize: Size | null = null;
  let immediateNext = false;
  let view = $state<Viewport | null>(null);
  let canvas: ReturnType<typeof GraphCanvas> | undefined = $state();
  let descriptionOpen = $state(false);

  const loop = new EvalLoop<EvaluateRequest, EvaluateResponse>(evaluate, {
    onResult: () => {
      if (player.any)
        requestAnimationFrame(() => {
          player.step();
          request(true);
        });
    },
  });

  function request(immediate = false) {
    if (!doc || !lastView || !lastSize) return;
    const exprs = $state.snapshot(doc.state.expressions) as Expression[];
    loop.request(evalRequest(exprs, lastView, lastSize, doc.state.settings.degrees ?? false, player.overrides()), immediate);
  }

  $effect(() => {
    if (!doc) return;
    // deep-track every row and the degrees setting
    void JSON.stringify(doc.state.expressions);
    void doc.state.settings.degrees;
    const imm = immediateNext;
    immediateNext = false;
    untrack(() => request(imm));
  });

  function onsettle(v: Viewport, s: Size) {
    lastView = v;
    lastSize = s;
    request(true);
  }

  const results = $derived(doc ? resultsById(loop.result, doc.state.expressions) : new Map<string, ExpressionResult>());
  const layers = $derived(doc ? buildLayers(doc.state.expressions, results) : []);
  const fits = $derived.by(() => {
    const m = new Map<string, { model: string; result: ExpressionResult }[]>();
    if (!doc) return m;
    for (const e of doc.state.expressions) {
      const r = results.get(e.id);
      const t = r?.regression?.source_table_id;
      if (r && t) m.set(t, [...(m.get(t) ?? []), { model: e.text, result: r }]);
    }
    return m;
  });
  const blank = $derived(doc ? doc.state.expressions.every((e) => !e.text.trim() && !e.table) : false);

  // ------------------------------------------------------------------ row operations
  function find(rid: string): Expression | undefined {
    return doc?.state.expressions.find((e) => e.id === rid);
  }
  function indexOf(rid: string): number {
    return doc?.state.expressions.findIndex((e) => e.id === rid) ?? -1;
  }
  async function focusRow(rid: string) {
    await tick();
    const el =
      document.getElementById(`expr-input-${rid}`) ??
      document.querySelector<HTMLElement>(`[data-testid="expr-row"][data-id="${CSS.escape(rid)}"] input, [data-testid="expr-row"][data-id="${CSS.escape(rid)}"] button`);
    el?.focus();
    activeId = rid;
  }
  function addRow(afterId?: string | null, row?: Partial<Expression>) {
    if (!doc) return;
    doc.mark();
    const list = doc.state.expressions;
    const e: Expression = { id: newId(), text: '', color: nextColor(list), ...row };
    const i = afterId ? indexOf(afterId) : list.length - 1;
    list.splice(i + 1, 0, e);
    doc.changed();
    void focusRow(e.id);
  }
  function addTable() {
    if (!doc) return;
    const [x, y] = nextTableNames(doc.state.expressions);
    addRow(activeId, { text: '', table: { columns: [{ name: x, values: [null, null, null] }, { name: y, values: [null, null, null] }] } });
  }

  const ops: RowOps = {
    text(rid, text) {
      const e = find(rid);
      if (!doc || !e || e.text === text) return;
      doc.mark(`text:${rid}`);
      e.text = text;
      doc.changed();
    },
    enter(rid) {
      addRow(rid);
    },
    move(rid, dir) {
      const list = doc?.state.expressions ?? [];
      const next = list[indexOf(rid) + dir];
      if (next) void focusRow(next.id);
    },
    reorder(rid, dir) {
      if (!doc) return;
      const list = doc.state.expressions;
      const i = indexOf(rid);
      const j = i + dir;
      if (i < 0 || j < 0 || j >= list.length) return;
      doc.mark();
      const [e] = list.splice(i, 1);
      if (e) list.splice(j, 0, e);
      doc.changed();
      void focusRow(rid);
    },
    remove(rid) {
      if (!doc) return;
      const list = doc.state.expressions;
      const i = indexOf(rid);
      if (i < 0) return;
      doc.mark();
      player.stop(rid);
      if (list.length === 1) {
        list[0] = { id: newId(), text: '', color: 1 };
        doc.changed();
        void focusRow(list[0].id);
        return;
      }
      list.splice(i, 1);
      doc.changed();
      const to = list[Math.max(0, i - 1)];
      if (to) void focusRow(to.id);
    },
    escape() {
      canvas?.focus();
    },
    toggleHidden(rid) {
      const e = find(rid);
      if (!doc || !e) return;
      doc.mark();
      e.hidden = !e.hidden;
      doc.changed();
    },
    style(rid, s) {
      const e = find(rid);
      if (!doc || !e) return;
      doc.mark();
      e.line_style = s;
      doc.changed();
    },
    duplicate(rid) {
      const e = find(rid);
      if (!e || !doc) return;
      addRow(rid, { ...$state.snapshot(e), id: newId(), color: nextColor(doc.state.expressions) });
    },
    addSlider(name, beforeId) {
      if (!doc) return;
      doc.mark();
      const i = indexOf(beforeId);
      doc.state.expressions.splice(Math.max(0, i), 0, { id: newId(), text: `${name} = 1` });
      doc.changed();
      immediateNext = true;
    },
    slider(rid, name, value, commit) {
      const e = find(rid);
      const r = results.get(rid);
      if (!doc || !e) return;
      player.stop(rid);
      const b = e.slider ?? (r?.slider ? { min: r.slider.min, max: r.slider.max, step: r.slider.step } : { min: -10, max: 10, step: 0.1 });
      doc.mark(`slider:${rid}`);
      if (!e.slider) e.slider = b;
      e.text = `${name} = ${fmtStep(value, b.step)}`;
      immediateNext = true;
      doc.changed();
      void commit;
    },
    bounds(rid, b) {
      const e = find(rid);
      if (!doc || !e) return;
      doc.mark();
      e.slider = b;
      doc.changed();
    },
    play(rid, from) {
      const e = find(rid);
      const r = results.get(rid);
      if (!doc || !e || !r?.slider) return;
      if (player.playing(rid)) {
        const t = player.stop(rid);
        if (t) {
          doc.mark();
          e.text = t;
          doc.changed();
        }
      } else {
        player.start(rid, r.slider.name, from, e.slider ?? r.slider);
        player.step();
        request(true);
      }
    },
    speed(rid, s) {
      player.setSpeed(rid, s);
    },
    table(rid, t) {
      const e = find(rid);
      if (!doc || !e) return;
      doc.mark(`table:${rid}`);
      e.table = t;
      doc.changed();
    },
    focus(rid) {
      activeId = rid;
    },
  };

  // ------------------------------------------------------------------ snapshot, share, conflict
  let snapOpen = $state(false);
  let snapLabel = $state('');
  let snapBusy = $state(false);
  let shareOpen = $state(false);
  let paletteOpen = $state(false);
  let conflictDismissed = $state(false);
  let conflictBusy = $state<'reload' | 'copy' | null>(null);

  function openSnapshot() {
    if (!doc) return;
    snapLabel = '';
    snapOpen = true;
  }
  async function takeSnapshot(e?: SubmitEvent) {
    e?.preventDefault();
    if (!doc || snapBusy) return;
    snapBusy = true;
    try {
      const ok = await doc.flush();
      if (!ok) {
        snapOpen = false;
        if (!doc.conflict) toasts.error('Could not save before the snapshot. Try again.');
        return;
      }
      const label = snapLabel.trim();
      await unwrap(api.POST('/api/graphs/{id}/versions', { params: { path: { id: gid } }, body: { base_revision: doc.revision, ...(label ? { label } : {}) } }));
      snapOpen = false;
      toasts.success('Snapshot saved');
    } catch (err) {
      snapOpen = false;
      if (err instanceof ApiError && err.status === 409 && String(err.problem?.type ?? '').endsWith('version-limit'))
        toasts.error('This graph already holds 200 named snapshots. Rename or remove older ones in History first.');
      else if (err instanceof ApiError && err.status === 409) doc.conflict = err.problem ?? { type: 'stale', title: 'Conflict', status: 409 };
      else toasts.error(`Snapshot failed. ${reason(err)}`);
    } finally {
      snapBusy = false;
    }
  }
  async function reloadFromServer() {
    if (!doc) return;
    conflictBusy = 'reload';
    try {
      const g = await unwrap(api.GET('/api/graphs/{id}', { params: { path: { id: gid } } }));
      player.stopAll();
      doc.reset(g);
      if (doc.state.expressions.length === 0) doc.state.expressions.push({ id: newId(), text: '', color: 1 });
      conflictDismissed = false;
      toasts.info('Loaded the newer version');
    } catch (e) {
      toasts.error(`Could not reload. ${reason(e)}`);
    } finally {
      conflictBusy = null;
    }
  }
  async function saveAsCopy() {
    if (!doc) return;
    conflictBusy = 'copy';
    try {
      const g = await unwrap(api.POST('/api/graphs', { body: { title: `${doc.title} (my copy)`.slice(0, 120), state: $state.snapshot(doc.state) } }));
      toasts.success('Saved as a copy');
      router.go(`/g/${g.id}`);
    } catch (e) {
      toasts.error(`Could not save a copy. ${reason(e)}`);
    } finally {
      conflictBusy = null;
    }
  }
  async function goHistory() {
    await doc?.flush();
    router.go(`/g/${gid}/history`);
  }

  // ------------------------------------------------------------------ title + save state
  let now = $state(Date.now());
  let titleDraft = $state('');
  $effect(() => {
    if (doc) titleDraft = doc.title;
  });
  $effect(() => {
    page.title = doc?.title ?? (loadError ? 'Could not open graph' : 'Loading graph');
  });
  const saveText = $derived.by(() => {
    if (!doc) return '';
    void now;
    switch (doc.saveStatus) {
      case 'saved':
        return doc.savedAt && Date.now() - doc.savedAt.getTime() > 45_000 ? `Saved ${relative(doc.savedAt)}` : 'Saved just now';
      case 'dirty':
      case 'saving':
        return 'Saving...';
      case 'offline':
        return 'Offline, will retry';
      case 'conflict':
        return 'Conflict';
      default:
        return 'Not saved';
    }
  });

  // ------------------------------------------------------------------ panel resize
  const PANEL_KEY = 'locus.panel';
  let panelW = $state(380);
  try {
    const v = Number(localStorage.getItem(PANEL_KEY));
    if (v >= 280 && v <= 560) panelW = v;
  } catch {
    /* storage blocked */
  }
  function setPanel(w: number) {
    panelW = Math.max(280, Math.min(560, Math.round(w)));
    try {
      localStorage.setItem(PANEL_KEY, String(panelW));
    } catch {
      /* storage blocked */
    }
  }
  function onSepDown(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const x0 = e.clientX;
    const w0 = panelW;
    const move = (ev: PointerEvent) => setPanel(w0 + ev.clientX - x0);
    const up = () => {
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  }

  // ------------------------------------------------------------------ shortcuts + lifecycle
  function onkeydown(e: KeyboardEvent) {
    if (!doc) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    const modal = document.querySelector('[aria-modal="true"]');
    if (mod && k === 'k') {
      e.preventDefault();
      paletteOpen = !paletteOpen;
    } else if (modal) {
      return;
    } else if (mod && k === 's') {
      e.preventDefault();
      openSnapshot();
    } else if (mod && (k === 'z' || k === 'y')) {
      e.preventDefault();
      if (k === 'y' || e.shiftKey) doc.redo();
      else doc.undo();
    } else if (e.altKey && e.code === 'KeyD') {
      e.preventDefault();
      descriptionOpen = !descriptionOpen;
    }
  }

  const commands: Command[] = [
    { label: 'Add expression', hint: 'Enter', run: () => addRow(activeId) },
    { label: 'Add table', keywords: 'data regression', run: addTable },
    { label: 'Take a snapshot', hint: 'Ctrl S', keywords: 'save version', run: openSnapshot },
    { label: 'Open history', keywords: 'versions restore', run: () => void goHistory() },
    { label: 'Share', keywords: 'link embed public', run: () => (shareOpen = true) },
    { label: 'Reset view', hint: 'Home', keywords: 'zoom', run: () => canvas?.reset() },
    {
      label: 'Set current view as home',
      keywords: 'viewport',
      run: () => {
        if (!doc || !view) return;
        doc.state.viewport = { ...view };
        doc.changed();
        toasts.success('Home view updated');
      },
    },
    { label: 'Toggle description', hint: 'Alt D', run: () => (descriptionOpen = !descriptionOpen) },
    {
      label: 'Toggle degrees / radians',
      keywords: 'angle trig',
      run: () => {
        if (!doc) return;
        doc.state.settings.degrees = !doc.state.settings.degrees;
        doc.changed();
        toasts.info(doc.state.settings.degrees ? 'Trig now uses degrees' : 'Trig now uses radians');
      },
    },
    { label: 'Undo', hint: 'Ctrl Z', run: () => doc?.undo() },
    { label: 'Redo', hint: 'Ctrl Shift Z', run: () => doc?.redo() },
    { label: 'Go to library', run: () => router.go('/') },
  ];

  onMount(() => {
    void load();
    const t = setInterval(() => (now = Date.now()), 20_000);
    const onhide = () => doc?.flushKeepalive();
    window.addEventListener('pagehide', onhide);
    return () => {
      clearInterval(t);
      window.removeEventListener('pagehide', onhide);
      void doc?.flush();
      doc?.dispose();
      loop.dispose();
      page.title = null;
    };
  });
</script>

<svelte:window {onkeydown} />

<div class="flex h-screen flex-col">
  <TopBar>
    {#snippet crumbs()}
      <a href="/" onclick={link} class="shrink-0 rounded-sm text-ink-2 hover:text-ink">Library /</a>
      {#if doc}
        <input
          class="title-input min-w-0 rounded-sm bg-transparent px-1 py-0.5 text-[15px] font-semibold text-ink hover:bg-surface-2"
          style="width: {Math.min(40, Math.max(8, titleDraft.length + 1))}ch"
          aria-label="Graph title"
          maxlength="120"
          bind:value={titleDraft}
          onkeydown={(e) => {
            if (e.key === 'Enter') e.currentTarget.blur();
            else if (e.key === 'Escape') {
              titleDraft = doc?.title ?? '';
              e.currentTarget.blur();
            }
          }}
          onblur={() => {
            if (titleDraft.trim()) doc?.rename(titleDraft);
            else titleDraft = doc?.title ?? '';
          }}
        />
      {/if}
    {/snippet}
    {#snippet status()}
      {#if doc}
        <span class="ml-2 flex items-center gap-1.5 whitespace-nowrap text-sm text-ink-2" data-testid="save-state" data-status={doc.saveStatus} title={doc.saveError ?? undefined}>
          {#if doc.saveStatus === 'saving' || doc.saveStatus === 'dirty'}
            <Spinner size={12} />
          {:else}
            <i
              class="h-2 w-2 rounded-full {doc.saveStatus === 'saved' ? 'bg-ok' : doc.saveStatus === 'offline' ? 'bg-warn' : 'bg-danger'}"
              aria-hidden="true"
            ></i>
          {/if}
          {saveText}
        </span>
      {/if}
    {/snippet}
    {#snippet actions()}
      <Button variant="ghost" onclick={() => (paletteOpen = true)}>Search commands <Kbd>Ctrl K</Kbd></Button>
      <Button variant="ghost" onclick={openSnapshot} disabled={!doc}>Snapshot <Kbd>Ctrl S</Kbd></Button>
      <Button onclick={goHistory} disabled={!doc}>History</Button>
      <Button variant="primary" onclick={() => (shareOpen = true)} disabled={!doc}>Share</Button>
    {/snippet}
  </TopBar>

  <main id="main" class="flex min-h-0 flex-1">
    {#if loadError}
      <div class="flex-1">
        <h1 class="sr-only">Could not open this graph</h1>
        <ErrorState title="Could not open this graph" message="It may have been deleted, or the server is unreachable." onretry={load} retryLabel="Try again">
          {#snippet actions()}<Button onclick={() => router.go('/')}>Back to library</Button>{/snippet}
        </ErrorState>
      </div>
    {:else}
      <h1 class="sr-only">{doc?.title ?? 'Loading graph'}</h1>
      <section
        class="flex shrink-0 flex-col border-r border-line bg-surface"
        style="width: {panelW}px"
        aria-label="Expressions"
        aria-busy={loading ? 'true' : undefined}
      >
        <div class="flex h-[57px] shrink-0 items-center justify-between border-b border-line px-4">
          <h2 class="text-2xs font-semibold uppercase tracking-[.06em] text-ink-2">
            Expressions{#if doc}<span class="num">&nbsp;·&nbsp;{doc.state.expressions.length}</span>{/if}
          </h2>
          <span class="num text-xs text-ink-3">Enter adds row</span>
        </div>
        {#if doc?.conflict && conflictDismissed}
          <div class="flex flex-wrap items-center gap-2 border-b border-danger/40 bg-danger-soft px-4 py-2.5 text-sm" role="alert" data-testid="conflict-banner">
            <p class="w-full font-semibold text-danger-ink">This graph changed elsewhere</p>
            <Button size="sm" onclick={saveAsCopy} loading={conflictBusy === 'copy'}>Save as copy</Button>
            <Button size="sm" variant="primary" onclick={reloadFromServer} loading={conflictBusy === 'reload'}>Reload</Button>
          </div>
        {/if}
        {#if loading || !doc}
          <ul class="flex-1" aria-hidden="true">
            {#each [70, 55, 80, 45] as w (w)}
              <li class="grid grid-cols-[44px_1fr] border-b border-line py-4">
                <span class="mx-auto h-[22px] w-[22px] rounded-full bg-surface-3"></span>
                <span class="flex flex-col gap-2 pr-4"><Skeleton width="{w}%" height={12} /><Skeleton width="{w - 20}%" height={10} /></span>
              </li>
            {/each}
          </ul>
        {:else}
          <ol class="min-h-0 flex-1 overflow-y-auto" role="list" aria-label="Expression list">
            {#each doc.state.expressions as e, i (e.id)}
              <ExpressionRow
                expr={e}
                index={i + 1}
                result={results.get(e.id)}
                fits={fits.get(e.id) ?? []}
                active={activeId === e.id}
                playing={player.playing(e.id)}
                speed={player.speed(e.id)}
                liveValue={player.value(e.id)}
                {ops}
              />
            {/each}
          </ol>
          <button type="button" class="flex h-11 shrink-0 items-center gap-2 border-t border-line px-4 text-sm text-ink-2 hover:bg-surface-2 hover:text-ink" onclick={() => addRow(null)}>
            <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M6 1.5v9M1.5 6h9" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg>
            Add expression <Kbd>Enter</Kbd>
          </button>
        {/if}
      </section>

      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize expression panel"
        aria-valuenow={panelW}
        aria-valuemin={280}
        aria-valuemax={560}
        tabindex="0"
        class="sep -ml-[3px] w-[5px] shrink-0 cursor-col-resize"
        onpointerdown={onSepDown}
        ondblclick={() => setPanel(380)}
        onkeydown={(e) => {
          if (e.key === 'ArrowLeft') setPanel(panelW - 16);
          else if (e.key === 'ArrowRight') setPanel(panelW + 16);
          else if (e.key === 'Home') setPanel(280);
          else if (e.key === 'End') setPanel(560);
          else return;
          e.preventDefault();
        }}
      ></div>

      <div class="relative min-w-0 flex-1" aria-busy={loading ? 'true' : undefined}>
        <GraphCanvas
          bind:this={canvas}
          bind:view
          bind:descriptionOpen
          descriptionKey="Alt+D"
          {layers}
          home={doc?.state.viewport ?? { xmin: -10, xmax: 10, ymin: -6.25, ymax: 6.25 }}
          {onsettle}
          refetching={loop.inflight}
          elapsedMs={loop.result?.elapsed_ms ?? null}
          truncated={loop.result?.truncated ?? false}
          description={blank ? '' : (loop.result?.description ?? '')}
          {activeId}
          grid={doc?.state.settings.grid ?? true}
          axisLabels={doc?.state.settings.axis_labels ?? true}
        >
          {#snippet center()}
            {#if loading}
              <span class="flex items-center gap-2 rounded-full border border-line bg-surface px-3 py-1.5 text-sm text-ink-2 shadow-[var(--shadow-1)]"><Spinner /> Loading graph</span>
            {:else if blank}
              <div class="pointer-events-auto flex flex-col items-center gap-2 rounded-[10px] bg-surface/90 px-5 py-4 text-center" data-state="empty">
                <p class="text-[15px] text-ink">Type <span class="num">y = x^2</span> to draw your first curve.</p>
                <Button variant="ghost" onclick={() => router.go('/#examples')}>Or try an example</Button>
              </div>
            {/if}
          {/snippet}
          {#snippet banner()}
            {#if loop.status === 'error'}
              <div class="flex items-center gap-3 rounded-[10px] border border-danger/40 bg-danger-soft px-3 py-2 text-sm shadow-[var(--shadow-2)]" role="alert" data-testid="eval-banner">
                <span class="text-danger-ink">Could not evaluate. Showing the last good result.</span>
                <Button size="sm" onclick={() => loop.retry()}>Retry</Button>
              </div>
            {:else if loop.status === 'rate-limited'}
              <div class="rounded-[10px] border border-warn/40 bg-warn-soft px-3 py-2 text-sm text-warn-ink shadow-[var(--shadow-2)]" role="status" data-testid="eval-banner">
                Too many requests. Slow down for a few seconds.
              </div>
            {:else if loop.status === 'busy'}
              <div class="rounded-full border border-line bg-surface px-3 py-1 text-xs text-ink-2 shadow-[var(--shadow-1)]" role="status" data-testid="eval-banner">
                The engine is busy. Retrying in a moment.
              </div>
            {/if}
          {/snippet}
        </GraphCanvas>
      </div>
    {/if}
  </main>
</div>

<Modal open={snapOpen} title="Name this snapshot" onclose={() => (snapOpen = false)}>
  <form id="snap-form" onsubmit={takeSnapshot} class="flex flex-col gap-2">
    <p>Optional. Snapshots appear in History, where you can compare and restore them.</p>
    <Input label="Snapshot name" bind:value={snapLabel} maxlength={80} placeholder="e.g. Added phase shift" />
  </form>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (snapOpen = false)}>Cancel</Button>
    <Button variant="primary" type="submit" form="snap-form" loading={snapBusy}>Save snapshot</Button>
  {/snippet}
</Modal>

<Modal open={Boolean(doc?.conflict) && !conflictDismissed} title="This graph changed elsewhere" onclose={() => (conflictDismissed = true)}>
  <p data-testid="conflict-dialog">Reload to see the newer version, or save yours as a copy.</p>
  {#snippet footer()}
    <Button onclick={saveAsCopy} loading={conflictBusy === 'copy'}>Save as copy</Button>
    <Button variant="primary" onclick={reloadFromServer} loading={conflictBusy === 'reload'}>Reload</Button>
  {/snippet}
</Modal>

{#if doc}
  <ShareModal open={shareOpen} graphId={gid} title={doc.title} bind:slug={doc.shareSlug} bind:profile={doc.shareProfile} onclose={() => (shareOpen = false)} />
{/if}
<CommandPalette bind:open={paletteOpen} actions={commands} />

<style>
  .title-input:focus-visible {
    outline: 2px solid var(--u-focus);
    outline-offset: 1px;
  }
  .sep {
    position: relative;
    z-index: 5;
  }
  .sep:hover,
  .sep:focus-visible {
    background: var(--u-accent);
    outline: none;
  }
</style>
