<script lang="ts">
  // SIGNATURE screen: the journey canvas with live dry-run counts from POST /journeys/{id}/simulate.
  import { onMount, tick, untrack } from 'svelte';
  import { ApiError, api, reason, unwrap } from '../lib/api/client';
  import type { Catalog, GraphValidation, Guardrails, Journey, JourneyVersion, NodeType, Port, Segment, Template } from '../lib/api/types';
  import Badge from '../lib/components/Badge.svelte';
  import Button from '../lib/components/Button.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { dateTime, int } from '../lib/format';
  import AddStepMenu from '../lib/journey/AddStepMenu.svelte';
  import CanvasView from '../lib/journey/CanvasView.svelte';
  import ConnectDialog from '../lib/journey/ConnectDialog.svelte';
  import { Editor } from '../lib/journey/editor.svelte';
  import { type DraftGraph, NODE_TYPES, fromApi, starterGraph, toApi } from '../lib/journey/graph';
  import NodeDrawer from '../lib/journey/NodeDrawer.svelte';
  import NodeList from '../lib/journey/NodeList.svelte';
  import Palette from '../lib/journey/Palette.svelte';
  import SimulationRail from '../lib/journey/SimulationRail.svelte';
  import { Simulation, type Source } from '../lib/journey/simulation.svelte';
  import TraceTimeline from '../lib/journey/TraceTimeline.svelte';
  import { link, router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { routeParam } from '.';

  const id = $derived(Number(routeParam(router.path, 'id')));

  const ed = new Editor();
  const sim = new Simulation(() => id);

  let journey = $state<Journey | null>(null);
  let loadError = $state<string | null>(null);
  let loading = $state(true);
  let segments = $state<Segment[]>([]);
  let templates = $state<Template[]>([]);
  let catalog = $state<Catalog | null>(null);
  let guardrails = $state<Guardrails | null>(null);
  let previewProfileId = $state<number | null>(null);
  let source = $state<Source>({ kind: 'real' });
  let mode = $state<'canvas' | 'list'>(router.query.get('view') === 'list' ? 'list' : 'canvas');
  let editing = $state<string | null>(null);
  let addOpen = $state(false);
  let connectFor = $state<{ id: string; port: Port | null } | null>(null);
  let statusMsg = $state('');
  let problemsOpen = $state(false);
  let versionsOpen = $state(false);
  let viewing = $state<JourneyVersion | null>(null);
  let draftBackup: DraftGraph | null = null;
  let publishOpen = $state(false);
  let publishing = $state(false);
  let publishIssues = $state<GraphValidation | null>(null);
  let statusBusy = $state(false);
  let tracePick = $state(false);
  let traceOpen = $state(false);

  // ---- load ----
  async function load() {
    loading = true;
    loadError = null;
    try {
      const j = await unwrap(api.GET('/api/journeys/{id}', { params: { path: { id } } }));
      journey = j;
      revision = j.revision;
      ed.readOnly = false;
      viewing = null;
      ed.load(fromApi(j.graph));
      savedVersion = ed.version;
      await tick();
      ed.fit();
    } catch (e) {
      loadError = reason(e);
    } finally {
      loading = false;
    }
  }
  onMount(() => {
    void load();
    void unwrap(api.GET('/api/segments')).then((s) => (segments = s)).catch(() => {});
    void unwrap(api.GET('/api/templates', { params: { query: {} } })).then((t) => {
      templates = t;
      ed.defaultTemplateId = (t.find((x) => x.channel === 'email') ?? t[0])?.id ?? null;
    }).catch(() => {});
    void unwrap(api.GET('/api/catalog')).then((c) => (catalog = c)).catch(() => {});
    void unwrap(api.GET('/api/guardrails')).then((g) => (guardrails = g)).catch(() => {});
    void unwrap(api.GET('/api/profiles', { params: { query: { page_size: 1 } } })).then((p) => (previewProfileId = p.items[0]?.id ?? null)).catch(() => {});
    return () => {
      sim.dispose();
      clearTimeout(saveTimer);
    };
  });

  // ---- simulation: every content change re-runs the dry-run on the current (draft) graph ----
  $effect(() => {
    void ed.version;
    void ed.external;
    const src = source;
    if (!journey) return;
    untrack(() => sim.request(ed.graph, src));
  });
  function rerun() {
    sim.request(ed.graph, source, 0);
  }

  // ---- autosave ----
  let revision = 0;
  let savedVersion = 0;
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let saveState = $state<'saved' | 'unsaved' | 'saving' | 'error'>('saved');
  let saving: Promise<void> | null = null;
  $effect(() => {
    const v = ed.version;
    if (!journey || ed.readOnly || v === savedVersion) return;
    untrack(() => {
      saveState = 'unsaved';
      clearTimeout(saveTimer);
      saveTimer = setTimeout(() => void save(), 800);
    });
  });
  async function save(): Promise<void> {
    clearTimeout(saveTimer);
    if (saving) await saving;
    if (!journey || ed.readOnly || ed.version === savedVersion) return;
    const v = ed.version;
    const graph = toApi($state.snapshot(ed.graph) as DraftGraph);
    saveState = 'saving';
    saving = (async () => {
      try {
        const j = await unwrap(api.PUT('/api/journeys/{id}', { params: { path: { id } }, body: { name: journey?.name ?? '', graph, revision } }));
        revision = j.revision;
        journey = { ...j, graph: journey?.graph ?? j.graph };
        savedVersion = v;
        saveState = ed.version === v ? 'saved' : 'unsaved';
      } catch (e) {
        saveState = 'error';
        if (e instanceof ApiError && e.status === 409) {
          toasts.error('This journey was changed somewhere else. Reload to get the latest draft.', { label: 'Reload', run: () => void load() });
        } else toasts.error(`Draft not saved: ${reason(e)}`, { label: 'Retry', run: () => void save() });
      }
    })();
    await saving;
    saving = null;
    if ((saveState as string) === 'unsaved') saveTimer = setTimeout(() => void save(), 800);
  }

  // ---- validation (from the latest API answer) ----
  const validation = $derived<GraphValidation | null>(sim.result && !sim.stale ? sim.result.validation : (sim.result?.validation ?? journey?.validation ?? null));
  const errors = $derived((validation?.issues ?? []).filter((i) => i.severity === 'error'));
  const issueMap = $derived.by(() => {
    const m = new Map<string, string[]>();
    for (const i of validation?.issues ?? []) if (i.node_id) m.set(i.node_id, [...(m.get(i.node_id) ?? []), i.message]);
    return m;
  });
  const names = {
    segment: (sid: number) => segments.find((s) => s.id === sid)?.name,
    template: (tid: number) => templates.find((t) => t.id === tid)?.name,
  };
  const nextVersion = $derived(Math.max(journey?.live_version ?? 0, ...(journey?.versions.map((v) => v.version) ?? [0])) + 1);

  function say(m: string) {
    statusMsg = m;
  }
  function focusNode(nid: string) {
    ed.selection = { kind: 'node', id: nid };
    problemsOpen = false;
    if (mode === 'list') editing = nid;
    else void tick().then(() => (document.querySelector(`[data-node="${CSS.escape(nid)}"]`) as HTMLElement | null)?.focus());
  }

  function addStep(t: NodeType, after: string | null = null) {
    const n = ed.add(t, undefined, after ?? undefined);
    addOpen = false;
    if (n) {
      say(`Added ${n.title}.`);
      if (mode === 'canvas') focusNode(n.id);
    }
  }
  function useStarter() {
    const ids = templates.filter((t) => t.channel === 'email').map((t) => t.id);
    const g = starterGraph(ids.length ? ids : templates.map((t) => t.id));
    ed.change((d) => {
      d.goal = g.goal;
      d.nodes = g.nodes;
      d.edges = g.edges;
    });
    ed.external++;
    void tick().then(() => ed.fit());
  }

  // ---- versions ----
  async function viewVersion(v: number) {
    versionsOpen = false;
    try {
      await save();
      const ver = await unwrap(api.GET('/api/journeys/{id}/versions/{version}', { params: { path: { id, version: v } } }));
      if (!viewing) draftBackup = $state.snapshot(ed.graph) as DraftGraph;
      viewing = ver;
      ed.readOnly = false;
      ed.load(fromApi(ver.graph));
      ed.readOnly = true;
      editing = null;
      void tick().then(() => ed.fit());
    } catch (e) {
      toasts.error(`Could not open v${v}: ${reason(e)}`);
    }
  }
  function backToDraft() {
    if (!draftBackup) return;
    ed.readOnly = false;
    ed.load(draftBackup);
    savedVersion = ed.version;
    viewing = null;
    draftBackup = null;
    void tick().then(() => ed.fit());
  }

  // ---- publish / pause ----
  async function publish() {
    if (!journey) return;
    publishing = true;
    try {
      await save();
      const r = await unwrap(api.POST('/api/journeys/{id}/publish', { params: { path: { id } }, body: { revision } }));
      publishOpen = false;
      toasts.success(`Published v${r.version.version}`);
      await load();
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        const v = (e.problem as unknown as { validation?: GraphValidation } | null)?.validation;
        if (v) publishIssues = v;
        else toasts.error(reason(e));
      } else toasts.error(`Not published: ${reason(e)}`);
    } finally {
      publishing = false;
    }
  }
  async function setStatus(status: 'live' | 'paused') {
    statusBusy = true;
    try {
      const j = await unwrap(api.POST('/api/journeys/{id}/status', { params: { path: { id } }, body: { status } }));
      journey = { ...j, graph: journey?.graph ?? j.graph };
      revision = j.revision;
      toasts.success(status === 'paused' ? `Journey paused. ${int(j.active_enrollments)} profiles stay in place.` : 'Resumed.');
    } catch (e) {
      toasts.error(reason(e));
    } finally {
      statusBusy = false;
    }
  }

  // ---- trace ----
  function openTrace(pid: number) {
    tracePick = false;
    traceOpen = true;
    void sim.loadTrace(ed.graph, source, pid);
  }

  // ---- keyboard ----
  let lastG = 0;
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || loading || !journey) return;
    if (document.querySelector('[aria-modal="true"]') || addOpen) return;
    const mod = e.metaKey || e.ctrlKey;
    const k = e.key.toLowerCase();
    if (mod && k === 'z') {
      e.preventDefault();
      if (e.shiftKey) ed.redo();
      else ed.undo();
      return;
    }
    if (mod && k === 'y') { e.preventDefault(); ed.redo(); return; }
    if (mod && k === 's') { e.preventDefault(); void save(); return; }
    if (mod || e.altKey || isTyping(e)) return;
    if (k === 'g') { lastG = Date.now(); return; }
    if (Date.now() - lastG < 1200) return; // "g then x" navigation belongs to the app shell
    const t = e.target as HTMLElement;
    const onNode = t.closest?.('[data-node]') as HTMLElement | null;
    const inDrawer = !!t.closest?.('[role="dialog"]');
    const sel = ed.selection;
    const handled = () => e.preventDefault();
    if (e.key === 'Escape') {
      if (editing) { editing = null; handled(); }
      else if (sel) { ed.selection = null; handled(); }
      return;
    }
    if (inDrawer) return;
    if (k === 'a') { handled(); addOpen = true; return; }
    if (k === 'f') { handled(); ed.fit(); return; }
    if (k === 'l') { handled(); mode = mode === 'canvas' ? 'list' : 'canvas'; return; }
    if (k === 't') { handled(); tracePick = true; return; }
    if (k === 'c' && sel?.kind === 'node') { handled(); connectFor = { id: sel.id, port: null }; return; }
    if ((e.key === 'Delete' || e.key === 'Backspace') && sel) { handled(); ed.deleteSelection(); say('Deleted.'); return; }
    if (e.key === 'Enter' && onNode && sel?.kind === 'node') { handled(); editing = sel.id; return; }
    if (e.key.startsWith('Arrow') && onNode && sel?.kind === 'node') {
      handled();
      const d = e.shiftKey ? 32 : 8;
      ed.nudge(sel.id, e.key === 'ArrowLeft' ? -d : e.key === 'ArrowRight' ? d : 0, e.key === 'ArrowUp' ? -d : e.key === 'ArrowDown' ? d : 0);
      return;
    }
    const typ = NODE_TYPES.find((m) => m.key === k);
    if (typ && !e.shiftKey && t.tagName !== 'BUTTON') {
      handled();
      addStep(typ.type, sel?.kind === 'node' ? sel.id : null);
    }
  }
  onMount(() => {
    window.addEventListener('keydown', onkeydown, { capture: true });
    return () => window.removeEventListener('keydown', onkeydown, { capture: true });
  });

  const statusBadge = $derived.by(() => {
    if (!journey) return { tone: 'neutral' as const, text: '' };
    if (journey.status === 'live') return { tone: 'ok' as const, text: `Live v${journey.live_version ?? ''}${journey.has_unpublished_changes ? ' · edited' : ''}` };
    if (journey.status === 'paused') return { tone: 'warn' as const, text: `Paused v${journey.live_version ?? ''}` };
    return { tone: 'warn' as const, text: journey.live_version ? `Draft · edited from v${journey.live_version}` : 'Draft' };
  });
</script>

<div class="flex h-[calc(100vh-3.5rem)] min-h-0 flex-col">
  <!-- Toolbar -->
  <div class="flex h-14 shrink-0 items-center gap-2 border-b border-line bg-surface px-4">
    {#if loading && !journey}
      <div class="flex flex-1 items-center gap-3" aria-busy="true" aria-label="Loading journey"><Skeleton width="220px" height={14} /><Skeleton width="90px" height={14} /></div>
      <h1 class="sr-only">Journey</h1>
    {:else if journey}
      <nav aria-label="Breadcrumb" class="flex min-w-0 items-center gap-1 text-base">
        <a href="/journeys" onclick={link} class="text-ink-2 hover:underline">Journeys</a><span class="text-ink-3" aria-hidden="true">/</span>
        <h1 class="truncate text-base font-semibold">{journey.name}</h1>
      </nav>
      <Badge tone={statusBadge.tone} dot>{statusBadge.text}</Badge>
      <span class="text-xs text-ink-3" aria-live="polite">
        {#if viewing}{:else if saveState === 'saving'}Saving...{:else if saveState === 'unsaved'}Unsaved changes{:else if saveState === 'error'}<span class="text-danger-ink">Not saved</span>{:else}Draft saved{/if}
      </span>
      <span class="mx-1 h-6 w-px bg-line" aria-hidden="true"></span>
      <Button size="sm" disabled={!ed.canUndo || ed.readOnly} aria-keyshortcuts="Control+Z" onclick={() => ed.undo()}>Undo</Button>
      <Button size="sm" disabled={!ed.canRedo || ed.readOnly} aria-keyshortcuts="Control+Shift+Z" onclick={() => ed.redo()}>Redo</Button>
      <Segmented label="View" size="sm" options={[{ value: 'canvas', label: 'Canvas' }, { value: 'list', label: 'List' }]} bind:value={mode} />
      <span class="flex-1"></span>
      <span class="sr-only" role="status">{statusMsg}</span>
      {#if statusMsg}<span class="max-w-64 truncate text-xs text-ink-2" aria-hidden="true">{statusMsg}</span>{/if}
      <div class="relative">
        {#if errors.length === 0}
          <span class="flex items-center gap-1.5 px-2 text-sm text-ok-ink"><span class="h-2 w-2 rounded-full bg-ok" aria-hidden="true"></span>Graph valid</span>
        {:else}
          <Button size="sm" variant="ghost" aria-expanded={problemsOpen} onclick={() => (problemsOpen = !problemsOpen)}>
            <span class="h-2 w-2 rounded-full bg-danger" aria-hidden="true"></span><span class="text-danger-ink">{errors.length} problem{errors.length === 1 ? '' : 's'}</span>
          </Button>
          {#if problemsOpen}
            <ul class="absolute right-0 top-10 z-40 w-80 rounded-md border border-line bg-surface p-1 shadow-[var(--shadow-2)]" aria-label="Problems">
              {#each validation?.issues ?? [] as i, n (n)}
                <li>
                  <button type="button" class="w-full rounded-sm px-2.5 py-1.5 text-left hover:bg-surface-2 disabled:cursor-default" disabled={!i.node_id} onclick={() => i.node_id && focusNode(i.node_id)}>
                    <span class={i.severity === 'error' ? 'text-danger-ink' : 'text-warn-ink'}>{i.severity === 'error' ? 'Error' : 'Warning'}:</span> {i.message}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
      </div>
      <div class="relative">
        <Button size="sm" aria-expanded={versionsOpen} disabled={!journey.versions.length} onclick={() => (versionsOpen = !versionsOpen)}>Version history</Button>
        {#if versionsOpen}
          <ul class="absolute right-0 top-10 z-40 w-72 rounded-md border border-line bg-surface p-1 shadow-[var(--shadow-2)]" aria-label="Versions">
            {#each journey.versions as v (v.version)}
              <li>
                <button type="button" class="flex w-full items-baseline gap-2 rounded-sm px-2.5 py-1.5 text-left hover:bg-surface-2" onclick={() => viewVersion(v.version)}>
                  <span class="num font-semibold">v{v.version}</span><span class="flex-1 text-xs text-ink-2">{dateTime(v.published_at)} · {v.published_by}</span>
                  <span class="num text-xs text-ink-3">{int(v.active_enrollments)} active</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
      {#if journey.status === 'live'}
        <Button size="sm" loading={statusBusy} onclick={() => setStatus('paused')}>Pause</Button>
      {:else if journey.status === 'paused'}
        <Button size="sm" loading={statusBusy} onclick={() => setStatus('live')}>Resume</Button>
      {/if}
      <Button size="sm" variant="primary" disabled={!!viewing} onclick={() => { publishIssues = null; publishOpen = true; }}>Publish v{nextVersion}</Button>
    {:else}
      <h1 class="text-base font-semibold">Journey</h1>
    {/if}
  </div>

  {#if viewing}
    <div class="flex items-center gap-3 border-b border-line bg-info-soft px-4 py-2 text-sm text-info-ink" role="status">
      Viewing v{viewing.version}, read only. Published {dateTime(viewing.published_at)} by {viewing.published_by}.
      <Button size="sm" onclick={backToDraft}>Back to draft</Button>
    </div>
  {/if}

  {#if loadError}
    <div class="p-6"><ErrorState message="Could not load this journey. {loadError}" onretry={load} /></div>
  {:else}
    <div class="relative flex min-h-0 flex-1">
      <Palette disabled={ed.readOnly || loading} onadd={(t) => addStep(t)} />
      <div class="relative flex min-w-0 flex-1 flex-col">
        {#if loading && !journey}
          <div class="canvas-loading relative flex-1 bg-canvas-bg" aria-busy="true" aria-label="Loading canvas">
            {#each [[60, 140], [280, 80], [280, 220]] as [x, y], i (i)}
              <div class="absolute flex h-[72px] w-[140px] flex-col gap-2 rounded-node border border-line bg-surface p-3" style="left:{x}px;top:{y}px"><Skeleton width="50%" /><Skeleton width="80%" /></div>
            {/each}
          </div>
        {:else if mode === 'canvas'}
          <CanvasView
            {ed}
            sim={sim.result}
            issues={issueMap}
            dim={!!sim.error}
            loading={!sim.result}
            {names}
            onedit={(nid) => (editing = nid)}
            onstatus={say}
          >
            {#snippet empty()}
              <div class="u-card flex w-96 flex-col items-center gap-3 p-6 text-center shadow-[var(--shadow-2)]">
                <h2 class="text-lg font-semibold">Empty track</h2>
                <p class="text-ink-2">Start with an entry rule, or begin from a starter graph.</p>
                <div class="flex gap-2">
                  <Button onclick={() => addStep('entry')}>Add entry</Button>
                  <Button variant="primary" onclick={useStarter}>Use starter graph (Welcome series)</Button>
                </div>
              </div>
            {/snippet}
          </CanvasView>
        {:else}
          <NodeList {ed} sim={sim.result} issues={issueMap} {names} onedit={(nid) => (editing = nid)} onconnect={(nid, p) => (connectFor = { id: nid, port: p ?? null })} onstatus={say} />
        {/if}
        <AddStepMenu open={addOpen} after={ed.selection?.kind === 'node' ? ed.selection.id : null} onpick={(t) => addStep(t, ed.selection?.kind === 'node' ? ed.selection.id : null)} onclose={() => (addOpen = false)} />
      </div>
      {#if loading && !journey}
        <aside class="w-[296px] border-l border-line bg-surface p-4" aria-busy="true" aria-label="Loading simulation">
          <Skeleton width="40%" height={14} />
          <div class="mt-4 grid grid-cols-2 gap-2">{#each [0, 1, 2, 3] as i (i)}<div class="h-16 rounded-md bg-surface-2"></div>{/each}</div>
        </aside>
      {:else}
        <SimulationRail {sim} bind:source {guardrails} nodeTitle={(nid) => ed.node(nid)?.title ?? nid} onrerun={rerun} ontrace={() => (tracePick = true)} />
      {/if}
    </div>
  {/if}
</div>

<NodeDrawer
  {ed}
  nodeId={editing}
  onclose={() => (editing = null)}
  sim={sim.result}
  issues={editing ? (issueMap.get(editing) ?? []) : []}
  {segments}
  {templates}
  {catalog}
  {guardrails}
  {previewProfileId}
/>

<ConnectDialog {ed} nodeId={connectFor?.id ?? null} initialPort={connectFor?.port ?? null} onclose={() => (connectFor = null)} onstatus={say} />

<ConfirmDialog
  open={publishOpen}
  title="Publish v{nextVersion}?"
  confirmLabel="Publish v{nextVersion}"
  busy={publishing}
  onconfirm={publish}
  oncancel={() => (publishOpen = false)}
>
  {@const v = publishIssues ?? validation}
  {@const errs = (v?.issues ?? []).filter((i) => i.severity === 'error')}
  {#if errs.length}
    <p class="text-danger-ink">{errs.length} problem{errs.length === 1 ? '' : 's'} must be fixed first:</p>
    <ul class="mt-1 list-disc pl-5">
      {#each errs as i, n (n)}<li>{#if i.node_id}<button type="button" class="underline" onclick={() => { publishOpen = false; focusNode(i.node_id as string); }}>{i.message}</button>{:else}{i.message}{/if}</li>{/each}
    </ul>
  {:else}
    <p>Graph valid. New entries use v{nextVersion}.</p>
  {/if}
  {#if journey && journey.live_version}
    <p class="mt-2"><span class="num">{int(journey.active_enrollments)}</span> profiles already in v{journey.live_version} finish on that version.</p>
  {/if}
</ConfirmDialog>

<Modal open={tracePick} title="Open a profile's trace" onclose={() => (tracePick = false)}>
  {#if !sim.result}
    <p class="flex items-center gap-2"><Spinner /> Waiting for the simulation...</p>
  {:else if sim.result.trace_candidates.length === 0}
    <p>No profiles entered this journey in the simulation.</p>
  {:else}
    <ul class="flex max-h-72 flex-col overflow-y-auto" aria-label="Profiles from this simulation">
      {#each sim.result.trace_candidates as c (c.profile_id)}
        <li>
          <button type="button" class="flex w-full items-baseline gap-2 rounded-sm px-2 py-1.5 text-left hover:bg-surface-2" onclick={() => openTrace(c.profile_id)}>
            <span class="font-medium text-ink">{c.name}</span><span class="flex-1"></span><span class="text-xs text-ink-3">ended at {ed.node(c.end_node_id)?.title ?? c.end_node_id}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</Modal>

<Drawer open={traceOpen} title="Why did {sim.trace?.profile_name ?? 'this profile'} go this way?" width={420} onclose={() => (traceOpen = false)}>
  {#if sim.traceLoading}
    <div aria-busy="true" aria-label="Loading trace"><table class="w-full"><tbody><SkeletonRows rows={5} cols={2} /></tbody></table></div>
  {:else if sim.traceError}
    <ErrorState compact message="Could not build the trace. {sim.traceError}" />
  {:else if sim.trace}
    <TraceTimeline trace={sim.trace} />
  {:else}
    <p class="text-ink-2">This profile has not entered this journey.</p>
  {/if}
</Drawer>

<svelte:window onclick={(e) => { if ((problemsOpen || versionsOpen) && !(e.target as Element).closest('.relative')) { problemsOpen = false; versionsOpen = false; } }} />
