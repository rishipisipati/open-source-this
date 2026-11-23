<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api, unwrap, ApiError, isAbort } from '../../api/client';
  import type { Principal, ReachPreview, ReachSummary, ReachTile, Role } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { router } from '../../router.svelte';
  import { session } from '../../session.svelte';
  import { onKeys, announce, isMod } from '../../keys';
  import { pushLayer } from '../../layers';
  import { Debounced } from '../../debounce';
  import { commitGrant } from '../../grants';
  import { principalKind, num } from '../../format';
  import { squarify } from '../../treemap';
  import PrincipalRail from './PrincipalRail.svelte';
  import Treemap, { tileKey, type TileDelta } from './Treemap.svelte';
  import SummaryStrip from './SummaryStrip.svelte';
  import TracePanel from './TracePanel.svelte';
  import GrantPreviewPanel from './GrantPreviewPanel.svelte';
  import ExposuresPanel from './ExposuresPanel.svelte';
  import MorePanel from './MorePanel.svelte';
  import EmptyState from '../../components/ui/EmptyState.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import PrincipalChip from '../../components/ui/PrincipalChip.svelte';
  import Icon from '../../components/ui/Icon.svelte';

  // ---- principals (rail) ----
  let principals = $state<Principal[]>([]);
  let pLoading = $state(true);
  let pFailed = $state(false);
  let filter = $state('');
  let filterInput: HTMLInputElement | null = $state(null);
  const fetchPrincipals = new Debounced(async (signal: AbortSignal, q: string) => {
    pLoading = true;
    try {
      const r = await unwrap(api.GET('/principals', { params: { query: q ? { q } : {} }, signal }));
      principals = r.principals;
      pFailed = false;
    } catch (e) {
      if (!isAbort(e)) pFailed = true;
    } finally {
      if (!signal.aborted) pLoading = false;
    }
  }, 0);
  onMount(() => fetchPrincipals.run(''));

  // Subject + level live in the URL (?p=&f=).
  const subjectId = $derived(router.get('p'));
  const folderId = $derived(router.get('f'));
  let knownSubject = $state<Principal | null>(null);
  const subject = $derived(principals.find((p) => p.id === subjectId) ?? (knownSubject?.id === subjectId ? knownSubject : null));

  const summary = new Resource<ReachSummary>();
  const loadSummary = (quiet = false) => {
    const pid = subjectId;
    if (!pid) return;
    const fid = folderId;
    void summary.load(
      (signal) => unwrap(api.GET('/reach/summary', { params: { query: { principal_id: pid, ...(fid ? { folder_id: fid } : {}) } }, signal })),
      { quiet },
    );
  };
  $effect(() => {
    void subjectId;
    void folderId;
    untrack(() => {
      panel = { kind: 'idle' };
      loadSummary();
    });
  });

  function selectSubject(p: Principal) {
    knownSubject = p;
    router.setQuery({ p: p.id, f: null });
  }
  function drill(t: ReachTile) {
    if (t.kind !== 'folder') return;
    router.setQuery({ f: t.folder_id });
  }
  function up() {
    const bc = summary.data?.breadcrumb ?? [];
    router.setQuery({ f: bc.length >= 1 ? (bc[bc.length - 1]?.id ?? null) : null });
  }

  // ---- side panel state ----
  type Panel =
    | { kind: 'idle' }
    | { kind: 'trace'; tile: ReachTile }
    | { kind: 'exposures' }
    | { kind: 'more'; tiles: ReachTile[] }
    | { kind: 'preview'; grantee: Principal; tile: ReachTile };
  let panel = $state<Panel>({ kind: 'idle' });
  let role = $state<Role>('viewer');
  let preview = $state<ReachPreview | null>(null);
  let pvLoading = $state(false);
  let pvError = $state<ApiError | null>(null);
  let commitError = $state<string | null>(null);
  let committing = $state(false);
  let previewLayer: (() => void) | null = null;

  const runPreview = new Debounced(async (signal: AbortSignal, grantee: Principal, tile: ReachTile, r: Role) => {
    pvLoading = true;
    pvError = null;
    preview = null;
    try {
      preview = await unwrap(
        api.POST('/reach/preview', {
          body: {
            changes: [{ op: 'grant_add', principal_id: grantee.id, item_id: tile.folder_id, role: r }],
            ...(subjectId ? { map: { principal_id: subjectId, folder_id: folderId ?? null } } : {}),
          },
          signal,
        }),
      );
    } catch (e) {
      if (!isAbort(e)) pvError = e instanceof ApiError ? e : null;
    } finally {
      if (!signal.aborted) pvLoading = false;
    }
  }, 150);

  function startPreview(grantee: Principal, tile: ReachTile) {
    commitError = null;
    panel = { kind: 'preview', grantee, tile };
    if (!previewLayer) previewLayer = pushLayer(cancelPreview);
    if (grantee.kind === 'agent') {
      runPreview.cancel();
      preview = null;
      pvLoading = false;
      return;
    }
    pvLoading = true;
    runPreview.run(grantee, tile, role);
  }
  function cancelPreview() {
    runPreview.cancel();
    preview = null;
    pvLoading = false;
    pvError = null;
    previewLayer?.();
    previewLayer = null;
    const p = panel;
    panel = p.kind === 'preview' ? { kind: 'trace', tile: p.tile } : { kind: 'idle' };
    if (picked) dropPicked(false);
  }
  // Role change re-runs the preview (debounced).
  let lastRole: Role = 'viewer';
  $effect(() => {
    const r = role;
    if (r === lastRole) return;
    lastRole = r;
    untrack(() => {
      if (panel.kind === 'preview' && panel.grantee.kind !== 'agent') {
        pvLoading = true;
        runPreview.run(panel.grantee, panel.tile, r);
      }
    });
  });

  async function commit() {
    if (panel.kind !== 'preview' || !preview || committing || session.writeBlock) return;
    const { grantee, tile } = panel;
    committing = true;
    commitError = null;
    try {
      await commitGrant({ principalId: grantee.id, itemId: tile.folder_id, role, policyVersion: preview.policy_version, onUndone: () => loadSummary(true) });
      previewLayer?.();
      previewLayer = null;
      preview = null;
      if (picked) dropPicked(false);
      panel = { kind: 'trace', tile };
      loadSummary(true);
    } catch (e) {
      if (e instanceof ApiError && e.code === 'stale_policy') {
        commitError = `${e.detail}`;
        runPreview.run(grantee, tile, role);
      } else commitError = e instanceof ApiError ? e.detail : 'Committing the grant failed.';
    } finally {
      committing = false;
    }
  }

  const deltas = $derived.by(() => {
    const m = new Map<string, TileDelta>();
    if (panel.kind === 'preview' && preview) for (const d of preview.tile_deltas) m.set(d.folder_id, d);
    return m;
  });

  // ---- keyboard pick-up ----
  let picked = $state<Principal | null>(null);
  let pickLayer: (() => void) | null = null;
  function pick(p: Principal) {
    if (picked?.id === p.id) return dropPicked(true);
    picked = p;
    if (!subjectId) selectSubject(p);
    pickLayer?.();
    pickLayer = pushLayer(() => dropPicked(true));
    announce(`${p.name} picked up. Move to a folder and press Enter.`);
  }
  function dropPicked(say: boolean) {
    if (say && picked) announce(`${picked.name} dropped.`);
    picked = null;
    pickLayer?.();
    pickLayer = null;
  }

  // ---- pointer drag ----
  let dragging = $state<Principal | null>(null);
  let ghost = $state<{ x: number; y: number } | null>(null);
  let dropKey = $state<string | null>(null);

  function tileAt(x: number, y: number): ReachTile | null {
    const el = document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-tile-key]');
    const key = el?.dataset.tileKey;
    return key ? (summary.data?.tiles.find((t) => tileKey(t) === key) ?? null) : null;
  }

  function dragStart(e: PointerEvent, p: Principal) {
    const sx = e.clientX;
    const sy = e.clientY;
    let started = false;
    const move = (ev: PointerEvent) => {
      if (!started) {
        if (Math.hypot(ev.clientX - sx, ev.clientY - sy) < 5) return;
        started = true;
        dragging = p;
        if (!subjectId) selectSubject(p);
        document.body.style.cursor = 'grabbing';
      }
      ghost = { x: ev.clientX, y: ev.clientY };
      const t = tileAt(ev.clientX, ev.clientY);
      const k = t ? tileKey(t) : null;
      if (k === dropKey) return;
      dropKey = k;
      if (t) startPreview(p, t);
      else if (panel.kind === 'preview') {
        runPreview.cancel();
        preview = null;
        pvLoading = false;
      }
    };
    const end = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
      document.body.style.cursor = '';
      if (!started) return;
      const stop = (ce: Event) => {
        ce.stopPropagation();
        ce.preventDefault();
      };
      window.addEventListener('click', stop, { capture: true, once: true });
      setTimeout(() => window.removeEventListener('click', stop, { capture: true }), 0);
      if (!dropKey && panel.kind === 'preview') cancelPreview();
      dragging = null;
      ghost = null;
      dropKey = null;
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
  }

  // ---- tile actions ----
  function onTileSelect(t: ReachTile) {
    if (picked) return startPreview(picked, t);
    if (panel.kind === 'preview') cancelPreview();
    panel = { kind: 'trace', tile: t };
  }
  function onTilePreview(t: ReachTile) {
    const g = picked ?? (subject && subject.kind !== 'agent' ? subject : null);
    if (g) startPreview(g, t);
    else onTileSelect(t);
  }

  // ---- screen keys ----
  onMount(() =>
    onKeys((e) => {
      if (isMod(e) && e.key === 'Enter') {
        if (panel.kind === 'preview') {
          void commit();
          return true;
        }
        return false;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) return false;
      if (e.key === '[' || e.key === ']') {
        const list = principals;
        if (!list.length) return true;
        const i = list.findIndex((p) => p.id === subjectId);
        const n = list[(i + (e.key === ']' ? 1 : -1) + list.length) % list.length];
        if (n) selectSubject(n);
        return true;
      }
      if (e.key === 'Backspace' && folderId) {
        up();
        return true;
      }
      return false;
    }),
  );

  const selectedKey = $derived(panel.kind === 'trace' || panel.kind === 'preview' ? tileKey(panel.tile) : null);
  const subjectName = $derived(summary.data?.principal.name ?? subject?.name ?? '');
  const skeletonRects = $derived(squarify([34, 22, 14, 10, 8, 6, 4, 2], { x: 0, y: 0, w: 100, h: 100 }));
  const canGrantSubject = $derived(!!subject && subject.kind !== 'agent');
</script>

<div class="flex h-full">
  <PrincipalRail
    {principals}
    loading={pLoading}
    failed={pFailed}
    subjectId={subjectId}
    pickedId={picked?.id ?? null}
    draggingId={dragging?.id ?? null}
    bind:filter
    bind:filterInput
    onfilter={(q) => fetchPrincipals.run(q.trim())}
    onselect={selectSubject}
    onpick={pick}
    ondragstart={dragStart}
    onretry={() => fetchPrincipals.run(filter.trim())}
  />

  <section class="flex min-w-0 flex-1 flex-col bg-canvas p-4" aria-label="Reach map">
    {#if !subjectId}
      <EmptyState
        icon="reach"
        title="Pick someone to see what they can reach"
        body="Select a person, guest, group or agent on the left, or drag one onto a folder to preview a grant."
      />
    {:else if summary.status === 'error'}
      <ErrorState title="Couldn't compute reach for {subject?.name ?? 'this principal'}" error={summary.error} onretry={() => loadSummary()} />
    {:else if summary.status !== 'ready' || !summary.data}
      <div class="flex h-16 items-center gap-6" aria-hidden="true">
        <div class="flex flex-col gap-2"><span class="skeleton h-9 w-56 rounded-md"></span><span class="skeleton h-3 w-44 rounded-sm"></span></div>
        <span class="skeleton h-2.5 flex-1 rounded-pill"></span>
      </div>
      <div class="mt-4 h-6"></div>
      <div class="relative mt-2 min-h-0 flex-1" aria-hidden="true">
        {#each skeletonRects as r, i (i)}
          <span class="skeleton absolute rounded-sm" style="left:calc({r.x}% + 1px);top:calc({r.y}% + 1px);width:calc({r.w}% - 2px);height:calc({r.h}% - 2px)"></span>
        {/each}
      </div>
      <span class="sr-only" role="status">Computing reach</span>
    {:else}
      {@const s = summary.data}
      <SummaryStrip
        summary={s}
        exposuresOpen={panel.kind === 'exposures'}
        onexposures={() => {
          if (panel.kind === 'preview') cancelPreview();
          panel = panel.kind === 'exposures' ? { kind: 'idle' } : { kind: 'exposures' };
        }}
      />
      <div class="mt-3 flex h-5 items-center gap-4 text-xs">
        <nav aria-label="Map level" class="min-w-0 flex-1">
          <ol class="flex items-center gap-1.5 text-muted">
            <li>
              {#if folderId}
                <button class="font-semibold text-ink hover:underline" onclick={() => router.setQuery({ f: null })}>All folders</button>
              {:else}<span class="font-semibold text-ink" aria-current="location">All folders</span>{/if}
            </li>
            {#each s.breadcrumb as b (b.id)}
              <li aria-hidden="true">/</li>
              <li><button class="hover:text-ink hover:underline" onclick={() => router.setQuery({ f: b.id })}>{b.name}</button></li>
            {/each}
            {#if s.folder}
              <li aria-hidden="true">/</li>
              <li class="font-semibold text-ink" aria-current="location">{s.folder.path.split('/').filter(Boolean).pop()}</li>
            {/if}
            <li aria-hidden="true">/</li>
            <li>{s.folder ? 'Subfolders' : 'Top-level folders'}, area = files</li>
          </ol>
        </nav>
        <div class="flex shrink-0 items-center gap-1.5 text-2xs text-muted" role="group" aria-label="Legend">
          <span>Reach</span>
          {#each [['bg-reach-none', '0%'], ['bg-reach-1', '1-25'], ['bg-reach-2', '26-60'], ['bg-reach-3', '61-99'], ['bg-reach-full', '100']] as [c, t] (t)}
            <span class="flex items-center gap-1"><span class="h-2.5 w-4.5 rounded-xs {c}"></span>{t}</span>
          {/each}
          <span class="flex items-center gap-1"><span class="hatch-blocked h-2.5 w-4.5 rounded-xs"></span>{#if s.totals.blocked_files}<span class="font-mono text-blocked tabular">{num(s.totals.blocked_files)}</span>{/if} blocked by rule</span>
        </div>
      </div>
      <div class="relative mt-3 min-h-0 flex-1">
        {#if s.tiles.length === 0}
          <EmptyState icon="folder" title="No folders here" body="This level has no subfolders or files." />
        {:else}
          <Treemap
            tiles={s.tiles}
            {subjectName}
            {selectedKey}
            {dropKey}
            {deltas}
            picked={!!picked}
            onselect={onTileSelect}
            ondrill={drill}
            onmore={(hidden) => {
              if (panel.kind === 'preview') cancelPreview();
              panel = { kind: 'more', tiles: hidden };
            }}
            onpreview={onTilePreview}
          />
        {/if}
      </div>
    {/if}
  </section>

  <aside class="flex w-side shrink-0 flex-col overflow-y-auto border-l border-line bg-surface p-4" aria-label="Reach details" aria-live="polite">
    {#if panel.kind === 'preview'}
      <GrantPreviewPanel
        grantee={panel.grantee}
        tile={panel.tile}
        bind:role
        {preview}
        loading={pvLoading}
        error={pvError}
        {commitError}
        {committing}
        disabledReason={session.writeBlock}
        oncancel={cancelPreview}
        oncommit={commit}
      />
    {:else if panel.kind === 'trace' && summary.data}
      <TracePanel
        subject={summary.data.principal}
        tile={panel.tile}
        canGrant={canGrantSubject}
        ongrant={() => panel.kind === 'trace' && onTilePreview(panel.tile)}
        onopen={(id) => router.go(`/files/${id}`)}
      />
    {:else if panel.kind === 'exposures' && summary.data}
      <ExposuresPanel exposures={summary.data.exposures} count={summary.data.exposures_count} subjectName={summary.data.principal.name} onopen={(id) => router.go('/files', { open: id })} />
    {:else if panel.kind === 'more'}
      <MorePanel tiles={panel.tiles} onselect={(t) => (panel = { kind: 'trace', tile: t })} />
    {:else}
      <h2 class="text-2xs font-semibold tracking-wider text-muted uppercase">How to read the map</h2>
      <div class="mt-3 flex flex-col gap-3 text-sm text-muted">
        <p>Each tile is a folder; its area is the number of files inside. Color shows how much of it {subjectName || 'the selected principal'} reaches. Hatching marks files a label rule blocks.</p>
        <p class="flex items-start gap-2"><Icon name="eye" class="mt-0.5" /> Click a tile, or press Enter on it, to see the trace: which grant, inheritance and rules decide access.</p>
        <p class="flex items-start gap-2"><Icon name="share" class="mt-0.5" /> Drag a person or group from the left onto a tile to preview a grant. Keyboard: Space picks up, Enter on a tile previews.</p>
        <p class="flex items-start gap-2"><Icon name="folder" class="mt-0.5" /> Press . to open a folder, Backspace to go up.</p>
      </div>
    {/if}
  </aside>
</div>

{#if dragging && ghost}
  <div class="pointer-events-none fixed z-70 -rotate-2" style="left:{ghost.x + 10}px;top:{ghost.y - 14}px" aria-hidden="true">
    <PrincipalChip kind={principalKind(dragging)} name={dragging.name} ghost />
  </div>
{/if}
