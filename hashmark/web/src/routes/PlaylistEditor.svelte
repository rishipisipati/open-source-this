<script lang="ts">
  // Playlist editor: clip list (reorder, trim, telestrate, remove + undo), stage with telestration,
  // Add clips drawer (session + code via the API sorter), and Present mode.
  import { onDestroy, tick } from 'svelte';
  import { api, unwrap, reason } from '../lib/api/client';
  import type { Instance, Match, Matrix, Playlist, PlaylistItem, Telestration } from '../lib/api/types';
  import { routeId } from '../lib/params.svelte';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { Transport } from '../lib/transport.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { tc, mmss, parseTc, matchTitle } from '../lib/time';
  import Player from '../lib/hm/Player.svelte';
  import ClipList from '../lib/hm/ClipList.svelte';
  import TeleShapes from '../lib/hm/TeleShapes.svelte';
  import TelestrationEditor from '../lib/hm/TelestrationEditor.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';

  const id = $derived(routeId());
  const transport = new Transport();
  let pl = $state<Playlist | null>(null);
  let pageState = $state<'loading' | 'error' | 'ready'>('loading');
  let name = $state('');
  let current = $state<number | null>(null);
  let holding = $state(false);
  let live = $state('');
  let holdTimer: ReturnType<typeof setTimeout> | undefined;

  function announce(m: string) {
    live = '';
    void tick().then(() => (live = m));
  }
  async function load() {
    pageState = 'loading';
    try {
      pl = await unwrap(api.GET('/api/playlists/{playlistId}', { params: { path: { playlistId: id } } }));
      name = pl.name;
      pageState = 'ready';
      const first = pl.items.find((i) => i.footage_available) ?? pl.items[0];
      if (first) select(first);
      if (router.query.get('present') === '1') void present();
    } catch {
      pageState = 'error';
    }
  }
  $effect(() => {
    if (id) void load();
  });
  onDestroy(() => {
    clearTimeout(holdTimer);
    transport.pause();
  });

  const item = $derived(pl?.items.find((i) => i.id === current) ?? null);
  const showTele = $derived(
    Boolean(item?.telestration) && (holding || (!transport.playing && Math.abs(transport.time - (item?.telestration?.at_ms ?? -1e9)) <= 40)),
  );

  function select(it: PlaylistItem) {
    stop();
    current = it.id;
    transport.seek(it.telestration?.at_ms ?? it.start_ms);
  }
  function stop() {
    clearTimeout(holdTimer);
    holding = false;
    transport.stopAt = null;
    transport.pause();
  }
  /** Play a clip: run to the telestration frame, hold it for show_ms, then finish; auto-advance in Present. */
  function playClip(it: PlaylistItem, auto: boolean) {
    stop();
    current = it.id;
    const t = it.telestration;
    const finish = () => {
      if (auto) next(1, true);
    };
    if (t && t.at_ms >= it.start_ms && t.at_ms <= it.end_ms) {
      transport.playRange(it.start_ms, t.at_ms, () => {
        holding = true;
        holdTimer = setTimeout(() => {
          holding = false;
          transport.playRange(t.at_ms, it.end_ms, finish);
        }, t.show_ms);
      });
    } else transport.playRange(it.start_ms, it.end_ms, finish);
  }
  function next(dir: 1 | -1, auto = false) {
    const list = (pl?.items ?? []).filter((i) => i.footage_available);
    const idx = list.findIndex((i) => i.id === current);
    const n = list[idx + dir];
    if (n) playClip(n, auto);
    else if (auto) stop();
  }

  // ---- rename
  async function rename() {
    if (!pl || !name.trim() || name.trim() === pl.name) {
      if (pl) name = pl.name;
      return;
    }
    try {
      pl = await unwrap(api.PATCH('/api/playlists/{playlistId}', { params: { path: { playlistId: id } }, body: { name: name.trim() } }));
      name = pl.name;
      toasts.success('Playlist renamed.');
    } catch (e) {
      toasts.error(`Couldn't rename. ${reason(e)}`);
    }
  }
  // ---- reorder (optimistic order, server reply authoritative)
  async function reorder(ids: number[]) {
    if (!pl) return;
    const before = pl;
    const byId = new Map(pl.items.map((i) => [i.id, i]));
    pl = { ...pl, items: ids.map((i) => byId.get(i)).filter((x): x is PlaylistItem => Boolean(x)) };
    try {
      pl = await unwrap(api.PUT('/api/playlists/{playlistId}/order', { params: { path: { playlistId: id } }, body: { item_ids: ids } }));
    } catch (e) {
      pl = before;
      toasts.error(`Couldn't reorder. ${reason(e)}`);
    }
  }
  // ---- trim
  let trimming = $state<PlaylistItem | null>(null);
  let trimS = $state('');
  let trimE = $state('');
  const trimErr = $derived.by(() => {
    const s = parseTc(trimS);
    const e = parseTc(trimE);
    return s == null || e == null ? 'Use mm:ss.mmm.' : e <= s ? 'End must be after start.' : null;
  });
  function openTrim(it: PlaylistItem) {
    trimming = it;
    trimS = tc(it.start_ms);
    trimE = tc(it.end_ms);
  }
  async function saveTrim() {
    if (!trimming || trimErr) return;
    try {
      pl = await unwrap(api.PATCH('/api/playlist-items/{itemId}', { params: { path: { itemId: trimming.id } }, body: { start_ms: parseTc(trimS) ?? 0, end_ms: parseTc(trimE) ?? 0 } }));
      trimming = null;
      toasts.success('Clip trimmed.');
    } catch (e) {
      toasts.error(`Couldn't trim the clip. ${reason(e)}`);
    }
  }
  // ---- telestration
  let teleFor = $state<PlaylistItem | null>(null);
  async function saveTele(t: Telestration | null) {
    if (!teleFor) return;
    try {
      pl = await unwrap(api.PATCH('/api/playlist-items/{itemId}', { params: { path: { itemId: teleFor.id } }, body: { telestration: t } }));
      const it = teleFor;
      teleFor = null;
      toasts.success('Telestration saved.');
      const fresh = pl.items.find((i) => i.id === it.id);
      if (fresh) select(fresh);
    } catch (e) {
      toasts.error(`Couldn't save the telestration. ${reason(e)}`);
    }
  }
  // ---- remove + undo
  async function removeClip(it: PlaylistItem) {
    if (!pl) return;
    const position = pl.items.findIndex((i) => i.id === it.id);
    try {
      await unwrap(api.DELETE('/api/playlist-items/{itemId}', { params: { path: { itemId: it.id } } }));
      pl = { ...pl, items: pl.items.filter((i) => i.id !== it.id) };
      if (current === it.id) current = null;
      toasts.info('Clip removed.', {
        label: 'Undo',
        run: async () => {
          if (it.instance_id == null) return toasts.error("This clip's instance was deleted, so it can't be restored.");
          try {
            pl = await unwrap(
              api.POST('/api/playlists/{playlistId}/items', {
                params: { path: { playlistId: id } },
                body: { position, items: [{ instance_id: it.instance_id, start_ms: it.start_ms, end_ms: it.end_ms, title: it.title, ...(it.telestration ? { telestration: it.telestration } : {}) }] },
              }),
            );
          } catch (e) {
            toasts.error(`Couldn't restore the clip. ${reason(e)}`);
          }
        },
      });
    } catch (e) {
      toasts.error(`Couldn't remove the clip. ${reason(e)}`);
    }
  }
  // ---- add clips (session + code; filtering is the API sorter)
  let adding = $state(false);
  let matches = $state<Match[]>([]);
  let addMatch = $state('');
  let addCode = $state('');
  let addMatrix = $state<Matrix | null>(null);
  let found = $state<Instance[] | null>(null);
  let chosen = $state(new Set<number>());
  let addBusy = $state(false);
  async function openAdd() {
    adding = true;
    try {
      matches = (await unwrap(api.GET('/api/matches'))).items;
      if (!addMatch && matches[0]) addMatch = String(matches[0].id);
    } catch {
      matches = [];
    }
  }
  $effect(() => {
    const mid = Number(addMatch);
    if (!adding || !mid) return;
    addCode = '';
    void unwrap(api.GET('/api/matches/{matchId}/matrix', { params: { path: { matchId: mid } } })).then((m) => (addMatrix = m)).catch(() => (addMatrix = null));
  });
  $effect(() => {
    const mid = Number(addMatch);
    const code = addCode;
    if (!adding || !mid) return;
    found = null;
    chosen = new Set();
    void unwrap(api.POST('/api/matches/{matchId}/sorter', { params: { path: { matchId: mid } }, body: { conditions: code ? [{ ref: 'code', id: Number(code), join: 'and', negate: false }] : [] } }))
      .then((r) => (found = r.instances))
      .catch(() => (found = []));
  });
  async function addChosen() {
    if (!chosen.size) return;
    addBusy = true;
    try {
      pl = await unwrap(api.POST('/api/playlists/{playlistId}/items', { params: { path: { playlistId: id } }, body: { items: [...chosen].map((instance_id) => ({ instance_id })) } }));
      toasts.success(`${chosen.size} clip${chosen.size === 1 ? '' : 's'} added.`);
      adding = false;
    } catch (e) {
      toasts.error(`Couldn't add clips. ${reason(e)}`);
    } finally {
      addBusy = false;
    }
  }

  // ---- present
  let presenting = $state(false);
  let hud = $state(true);
  let hudTimer: ReturnType<typeof setTimeout> | undefined;
  let stage: HTMLDivElement | null = $state(null);
  function poke() {
    hud = true;
    clearTimeout(hudTimer);
    hudTimer = setTimeout(() => (hud = false), 2000);
  }
  async function present() {
    const first = pl?.items.find((i) => i.footage_available);
    if (!first) return toasts.warn('No playable clips in this playlist.');
    presenting = true;
    poke();
    await tick();
    stage?.focus();
    void stage?.requestFullscreen?.().catch(() => undefined);
    playClip(first, true);
  }
  function exitPresent() {
    presenting = false;
    stop();
    if (document.fullscreenElement) void document.exitFullscreen().catch(() => undefined);
    router.setQuery({ present: null });
  }
  function presentKey(e: KeyboardEvent) {
    poke();
    if (e.key === 'Escape') exitPresent();
    else if (e.key === ' ') {
      if (transport.playing) transport.pause();
      else if (item) playClip(item, true);
    } else if (e.key === 'ArrowRight') next(1, true);
    else if (e.key === 'ArrowLeft') next(-1, true);
    else return;
    e.preventDefault();
  }
  const position = $derived(pl ? pl.items.findIndex((i) => i.id === current) + 1 : 0);

  function onkeydown(e: KeyboardEvent) {
    if (presenting || e.defaultPrevented || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if ((e.key === 'f' || e.key === 'F') && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      void present();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="flex flex-none flex-col gap-3 p-3" style="height: calc(100vh - 56px)">
  {#if pageState === 'error'}
    <div class="grid flex-1 place-items-center" data-state="error"><ErrorState message="Couldn't load this playlist." onretry={load} /></div>
  {:else if pageState === 'loading' || !pl}
    <div aria-busy="true"><h1 class="sr-only">Loading playlist</h1><table class="w-full"><tbody><SkeletonRows rows={6} cols={4} /></tbody></table></div>
  {:else}
    <div class="flex items-end gap-3">
      <h1 class="sr-only">{pl.name}</h1>
      <Input label="Playlist name" hideLabel bind:value={name} class="w-80 font-display text-base font-semibold" onblur={rename} onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && (e.currentTarget as HTMLInputElement).blur()} />
      <span class="num text-xs text-ink-3">{pl.items.length} clips · {mmss(pl.items.reduce((a, i) => a + (i.end_ms - i.start_ms), 0))}</span>
      <div class="flex-1"></div>
      <Button onclick={openAdd}>Add clips</Button>
      <Button variant="primary" onclick={present} disabled={!pl.items.length} title="Present (F)">Present</Button>
    </div>
    <div class="flex min-h-0 flex-1 gap-3">
      <section class="u-card w-[420px] flex-none overflow-auto" aria-label="Clips">
        {#if !pl.items.length}
          <EmptyState compact message="This playlist has no clips. Add clips from Analyze or press Add clips." />
        {:else}
          <ClipList
            items={pl.items}
            {current}
            playing={transport.playing || holding}
            onselect={select}
            onreorder={reorder}
            ontrim={openTrim}
            ontelestrate={(it) => (teleFor = it)}
            onremove={removeClip}
            {announce}
          />
        {/if}
      </section>
      <section class="u-card flex min-w-0 flex-1 flex-col gap-2 p-2" aria-label="Stage">
        {#if item && !presenting}
          {#key item.match_id}
            <Player {transport} matchId={item.match_id} kind={item.match_kind} durationMs={null} onprev={() => next(-1)} onnext={() => next(1)}>
              {#snippet overlay()}
                {#if showTele && item.telestration}
                  <svg viewBox="0 0 1000 562" preserveAspectRatio="none" class="pointer-events-none absolute inset-0 h-full w-full" role="img" aria-label="Telestration, {item.telestration.shapes.length} shapes">
                    <TeleShapes shapes={item.telestration.shapes} />
                  </svg>
                {/if}
              {/snippet}
            </Player>
          {/key}
          <div class="flex items-center gap-2">
            <span class="font-medium">{item.title}</span>
            <span class="num text-xs text-ink-3">{tc(item.start_ms)} - {tc(item.end_ms)}</span>
            <div class="flex-1"></div>
            <Button size="sm" onclick={() => playClip(item, false)}>Play clip</Button>
            <Button size="sm" onclick={() => (teleFor = item)}>Telestrate</Button>
          </div>
        {:else if !presenting}
          <p class="m-auto text-ink-2">Select a clip to preview it.</p>
        {/if}
      </section>
    </div>
  {/if}
  <div class="sr-only" aria-live="polite" role="status">{live}</div>
</div>

{#if presenting && pl}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    bind:this={stage}
    role="region"
    aria-label="Playlist presentation"
    tabindex="0"
    class="fixed inset-0 z-[70] grid place-items-center bg-black {hud ? '' : 'cursor-none'}"
    onkeydown={presentKey}
    onpointermove={poke}
  >
    {#if item}
      <div class="w-full max-w-[calc(100vh*16/9)]">
        {#key item.match_id}
          <Player {transport} matchId={item.match_id} kind={item.match_kind} durationMs={null} controls={false} compact>
            {#snippet overlay()}
              {#if holding && item.telestration}
                <svg viewBox="0 0 1000 562" preserveAspectRatio="none" class="pointer-events-none absolute inset-0 h-full w-full" role="img" aria-label="Telestration"><TeleShapes shapes={item.telestration.shapes} /></svg>
              {/if}
            {/snippet}
          </Player>
        {/key}
      </div>
      <div class="absolute inset-x-0 bottom-0 flex items-center gap-3 bg-black/60 px-6 py-3 text-white transition-opacity {hud ? 'opacity-100' : 'opacity-0'}">
        <span class="font-medium">{item.title}</span>
        <span class="num">{position} / {pl.items.length}</span>
        <div class="flex-1"></div>
        <span class="text-xs">Space pause · Left/Right clips · Esc exit</span>
        <button type="button" class="u-btn h-8 border-white/40 px-3 text-white" onclick={exitPresent}>Exit</button>
      </div>
    {/if}
  </div>
{/if}

<Modal open={trimming != null} title="Trim clip" onclose={() => (trimming = null)}>
  <div class="grid grid-cols-2 gap-3">
    <Input label="Start" numeric bind:value={trimS} />
    <Input label="End" numeric bind:value={trimE} error={trimErr} />
  </div>
  {#snippet footer()}
    <Button onclick={() => (trimming = null)}>Cancel</Button>
    <Button variant="primary" disabled={Boolean(trimErr)} onclick={saveTrim}>Save</Button>
  {/snippet}
</Modal>

{#if teleFor}
  <TelestrationEditor item={teleFor} onclose={() => (teleFor = null)} onsave={saveTele} />
{/if}

<Drawer open={adding} title="Add clips" onclose={() => (adding = false)} width={480}>
  <div class="flex flex-col gap-3 p-4">
    <Select label="Session" bind:value={addMatch} options={matches.map((m) => ({ value: String(m.id), label: matchTitle(m) }))} />
    <Select label="Code" bind:value={addCode} options={[{ value: '', label: 'All codes' }, ...(addMatrix?.rows ?? []).map((r) => ({ value: String(r.button_id), label: r.code_name }))]} />
    {#if found == null}
      <table class="w-full" aria-busy="true"><tbody><SkeletonRows rows={4} cols={3} /></tbody></table>
    {:else if !found.length}
      <EmptyState compact message="Nothing matches this query." />
    {:else}
      <ul class="flex max-h-[50vh] flex-col overflow-auto">
        {#each found as i (i.id)}
          <li>
            <label class="flex items-center gap-2 rounded-sm px-2 py-1 hover:bg-surface-2">
              <input type="checkbox" checked={chosen.has(i.id)} onchange={() => { const n = new Set(chosen); if (n.has(i.id)) n.delete(i.id); else n.add(i.id); chosen = n; }} />
              <span class="num text-xs">{tc(i.start_ms)}</span><span>{i.code_name}</span><span class="text-xs text-ink-3">{i.labels.map((l) => l.name).join(', ')}</span>
            </label>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
  {#snippet footer()}
    <Button onclick={() => (adding = false)}>Cancel</Button>
    <Button variant="primary" loading={addBusy} disabled={!chosen.size} onclick={addChosen}>Add {chosen.size || ''} clips</Button>
  {/snippet}
</Drawer>
