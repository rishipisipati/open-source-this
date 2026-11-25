<script lang="ts">
  // Code (SIGNATURE): player + code window grid + live multi-lane timeline. Every press, trim and delete
  // goes to the API; the returned instances are authoritative.
  import { onDestroy, tick } from 'svelte';
  import { api, unwrap, reason } from '../lib/api/client';
  import type { CodeWindow, CodeWindowSummary, Instance, InstanceChange, Match } from '../lib/api/types';
  import { routeId } from '../lib/params.svelte';
  import { router, link } from '../lib/router.svelte';
  import { shell } from '../lib/stores/shell.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { Transport, transportKey } from '../lib/transport.svelte';
  import { hotkeyOf } from '../lib/codes';
  import { isTyping } from '../lib/components/rowNav';
  import { mmss, matchTitle } from '../lib/time';
  import Player from '../lib/hm/Player.svelte';
  import CodeGrid from '../lib/hm/CodeGrid.svelte';
  import Timeline, { type Lane } from '../lib/hm/Timeline.svelte';
  import ShortcutsModal from '../lib/hm/ShortcutsModal.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Button from '../lib/components/Button.svelte';

  const id = $derived(routeId());
  const transport = new Transport();
  let match = $state<Match | null>(null);
  let windows = $state<CodeWindowSummary[]>([]);
  let win = $state<CodeWindow | null>(null);
  let instances = $state<Instance[]>([]);
  let pageState = $state<'loading' | 'error' | 'ready'>('loading');
  let tlState = $state<'loading' | 'error' | 'ready'>('loading');
  let winError = $state(false);
  let selectedId = $state<number | null>(null);
  let lastCreated = $state<number | null>(null);
  let pending = $state(new Set<number>());
  let flash = $state<number | null>(null);
  let shake = $state<number | null>(null);
  let live = $state('');
  let help = $state(false);
  let tlHeight = $state(280);
  let inflight = 0;
  type Undo = { kind: 'create'; id: number } | { kind: 'delete'; inst: Instance } | { kind: 'trim'; id: number; s: number; e: number };
  const undoStack: Undo[] = [];

  function announce(m: string) {
    live = '';
    void tick().then(() => (live = m));
  }
  function saving(d: number) {
    inflight += d;
    shell.saving = inflight > 0 ? 'saving' : 'saved';
  }

  async function loadInstances() {
    tlState = 'loading';
    try {
      instances = await unwrap(api.GET('/api/matches/{matchId}/instances', { params: { path: { matchId: id } } }));
      lastCreated = instances.reduce<number | null>((a, i) => (a == null || i.id > a ? i.id : a), null);
      tlState = 'ready';
    } catch {
      tlState = 'error';
    }
  }
  async function loadWindow(wid: number | null) {
    winError = false;
    if (wid == null) {
      win = null;
      return;
    }
    try {
      win = await unwrap(api.GET('/api/code-windows/{codeWindowId}', { params: { path: { codeWindowId: wid } } }));
    } catch {
      winError = true;
    }
  }
  async function load() {
    pageState = 'loading';
    try {
      const [m, ws] = await Promise.all([
        unwrap(api.GET('/api/matches/{matchId}', { params: { path: { matchId: id } } })),
        unwrap(api.GET('/api/code-windows')),
      ]);
      match = m;
      windows = ws;
      shell.crumb = { id: m.id, name: matchTitle(m), view: 'code' };
      pageState = 'ready';
      await Promise.all([loadWindow(m.code_window_id ?? ws[0]?.id ?? null), loadInstances()]);
    } catch {
      pageState = 'error';
    }
  }
  $effect(() => {
    if (id) void load();
  });
  onDestroy(() => {
    shell.crumb = null;
    shell.saving = null;
    transport.pause();
  });

  // ---- derived view state (display only; counts are of the server's instances)
  const labelIds = $derived(new Map((win?.label_groups ?? []).flatMap((g) => g.labels.map((l) => [l.id ?? 0, l.name] as const))));
  const counts = $derived.by(() => {
    const m = new Map<number, number>();
    for (const i of instances) m.set(i.button_id, (m.get(i.button_id) ?? 0) + 1);
    return m;
  });
  const running = $derived(new Map(instances.filter((i) => i.end_ms == null).map((i) => [i.button_id, i])));
  const target = $derived(instances.find((i) => i.id === lastCreated) ?? null);
  const activeLabels = $derived(new Set(target?.labels.map((l) => l.id) ?? []));
  const lanes = $derived.by(() => {
    const out: Lane[] = (win?.buttons ?? []).map((b) => ({ button_id: b.id ?? 0, name: b.name, color_token: b.color_token, kind: b.kind }));
    const seen = new Set(out.map((l) => l.button_id));
    for (const i of instances)
      if (!seen.has(i.button_id)) {
        seen.add(i.button_id);
        out.push({ button_id: i.button_id, name: i.code_name, color_token: i.color_token, kind: i.kind });
      }
    return out;
  });
  const hotkeyMap = $derived(
    new Map<string, { id: number; name: string }>([
      ...(win?.buttons ?? []).filter((b) => b.hotkey).map((b) => [b.hotkey as string, { id: b.id ?? 0, name: b.name }] as const),
      ...(win?.label_groups ?? []).flatMap((g) => g.labels.filter((l) => l.hotkey).map((l) => [l.hotkey as string, { id: l.id ?? 0, name: l.name }] as const)),
    ]),
  );
  const duration = $derived(match?.duration_ms ?? transport.duration);

  // ---- server writes
  function apply(ch: InstanceChange) {
    const byId = new Map(instances.map((i) => [i.id, i]));
    for (const i of ch.instances) byId.set(i.id, i);
    instances = [...byId.values()].sort((a, b) => a.start_ms - b.start_ms || a.id - b.id);
  }
  let chain: Promise<unknown> = Promise.resolve();
  /** Presses are serialised per match so "label attaches to the most recent instance" stays true. */
  function press(buttonId: number) {
    const isLabel = labelIds.has(buttonId);
    const t = transport.time;
    pending = new Set(pending).add(buttonId);
    flash = buttonId;
    setTimeout(() => flash === buttonId && (flash = null), 120);
    chain = chain.then(async () => {
      saving(1);
      try {
        const body = isLabel ? { button_id: buttonId, t_ms: t, ...(lastCreated ? { target_instance_id: lastCreated } : {}) } : { button_id: buttonId, t_ms: t };
        const ch = await unwrap(api.POST('/api/matches/{matchId}/instances', { params: { path: { matchId: id } }, body }));
        apply(ch);
        const p = ch.instances.find((i) => i.id === ch.primary_id);
        if (ch.action === 'created' || ch.action === 'started') {
          lastCreated = ch.primary_id;
          undoStack.push({ kind: 'create', id: ch.primary_id });
        }
        const nm = isLabel ? labelIds.get(buttonId) : p?.code_name;
        announce(
          ch.action === 'created' ? `${nm} added at ${mmss(t)}`
          : ch.action === 'started' ? `${nm} started at ${mmss(t)}`
          : ch.action === 'stopped' ? `${nm} stopped at ${mmss(t)}`
          : ch.action === 'labelled' ? `${nm} added to ${p?.code_name ?? 'instance'}`
          : ch.action === 'unlabelled' ? `${nm} removed from ${p?.code_name ?? 'instance'}`
          : `${nm} updated`,
        );
      } catch {
        toasts.error(isLabel ? "Couldn't attach that label. Try again." : "Couldn't save that instance. It was not added. Try again.");
        shake = buttonId;
        setTimeout(() => shake === buttonId && (shake = null), 250);
      } finally {
        saving(-1);
        const n = new Set(pending);
        n.delete(buttonId);
        pending = n;
      }
    });
  }
  async function trim(iid: number, s: number, e: number, record = true) {
    const before = instances.find((i) => i.id === iid);
    saving(1);
    try {
      const ch = await unwrap(api.PATCH('/api/instances/{instanceId}', { params: { path: { instanceId: iid } }, body: { start_ms: s, end_ms: e } }));
      apply(ch);
      if (record && before && before.end_ms != null) undoStack.push({ kind: 'trim', id: iid, s: before.start_ms, e: before.end_ms });
      if (ch.adjusted) toasts.info("Your changes were saved with the server's timing.");
      return ch;
    } catch (err) {
      toasts.error(`Couldn't save that trim. ${reason(err)}`);
      throw err;
    } finally {
      saving(-1);
    }
  }
  async function remove(iid: number, record = true) {
    const inst = instances.find((i) => i.id === iid);
    if (!inst) return;
    saving(1);
    try {
      await unwrap(api.DELETE('/api/instances/{instanceId}', { params: { path: { instanceId: iid } } }));
      instances = instances.filter((i) => i.id !== iid);
      if (selectedId === iid) selectedId = null;
      if (record) undoStack.push({ kind: 'delete', inst });
      announce(`${inst.code_name} deleted`);
      toasts.info('Instance deleted.', { label: 'Undo', run: () => void restore(inst) });
    } catch (err) {
      toasts.error(`Couldn't delete that instance. ${reason(err)}`);
    } finally {
      saving(-1);
    }
  }
  async function restore(inst: Instance) {
    saving(1);
    try {
      const ch = await unwrap(
        api.POST('/api/matches/{matchId}/instances', {
          params: { path: { matchId: id } },
          body: { button_id: inst.button_id, start_ms: inst.start_ms, end_ms: inst.end_ms ?? inst.start_ms + 1000, label_ids: inst.labels.map((l) => l.id), notes: inst.notes },
        }),
      );
      apply(ch);
      selectedId = ch.primary_id;
    } catch (err) {
      toasts.error(`Couldn't restore that instance. ${reason(err)}`);
    } finally {
      saving(-1);
    }
  }
  async function manual(buttonId: number, s: number, e: number) {
    try {
      const ch = await unwrap(api.POST('/api/matches/{matchId}/instances', { params: { path: { matchId: id } }, body: { button_id: buttonId, start_ms: s, end_ms: e } }));
      apply(ch);
      undoStack.push({ kind: 'create', id: ch.primary_id });
      selectedId = ch.primary_id;
    } catch (err) {
      toasts.error(`Couldn't add that instance. ${reason(err)}`);
    }
  }
  async function undo() {
    const u = undoStack.pop();
    if (!u) return announce('Nothing to undo');
    if (u.kind === 'create') await remove(u.id, false);
    else if (u.kind === 'delete') await restore(u.inst);
    else await trim(u.id, u.s, u.e, false).catch(() => undefined);
  }
  async function switchWindow(wid: number) {
    if (!match) return;
    try {
      match = await unwrap(api.PATCH('/api/matches/{matchId}', { params: { path: { matchId: id } }, body: { code_window_id: wid } }));
      await loadWindow(wid);
    } catch (err) {
      toasts.error(`Couldn't switch the code window. ${reason(err)}`);
    }
  }
  async function reportDuration(ms: number) {
    try {
      match = await unwrap(api.PATCH('/api/matches/{matchId}', { params: { path: { matchId: id } }, body: { duration_ms: ms } }));
    } catch {
      /* keeps the local duration; the next load retries */
    }
  }
  function jump(dir: 1 | -1) {
    const now = transport.time;
    const list = dir > 0 ? instances.filter((i) => i.start_ms > now + 1) : instances.filter((i) => i.start_ms < now - 1).reverse();
    const n = list[0];
    if (n) {
      transport.seek(n.start_ms);
      selectedId = n.id;
    }
  }

  // ---- keyboard: window hotkeys first, then transport; capture phase so App's g/t shortcuts don't fire.
  let gAt = 0;
  function onkey(e: KeyboardEvent) {
    if (e.defaultPrevented || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      void undo();
      return;
    }
    const inTimeline = (e.target as Element | null)?.closest?.('[role="grid"]');
    const hk = hotkeyOf(e);
    if (hk) {
      const b = hotkeyMap.get(hk);
      if (b) {
        e.preventDefault();
        e.stopPropagation();
        press(b.id);
        return;
      }
    }
    if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.toLowerCase() === 'g') {
      gAt = Date.now();
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (e.key.toLowerCase() === 'a' && Date.now() - gAt < 1200) {
      e.preventDefault();
      e.stopPropagation();
      router.go(`/sessions/${id}/analyze`);
      return;
    }
    if (inTimeline && ['Home', 'End'].includes(e.key)) return;
    if (transportKey(e, transport, { prev: () => jump(-1), next: () => jump(1), help: () => (help = true) })) {
      e.stopPropagation();
      return;
    }
    if (/^[a-z0-9]$/i.test(e.key) && !e.ctrlKey && !e.metaKey && !e.altKey) e.stopPropagation(); // letters belong to coding here
  }
  $effect(() => {
    window.addEventListener('keydown', onkey, { capture: true });
    return () => window.removeEventListener('keydown', onkey, { capture: true });
  });

  // ---- splitter
  function splitKey(e: KeyboardEvent) {
    if (e.key === 'ArrowUp') tlHeight = Math.min(520, tlHeight + 20);
    else if (e.key === 'ArrowDown') tlHeight = Math.max(160, tlHeight - 20);
    else return;
    e.preventDefault();
  }
  function splitDrag(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const y0 = e.clientY;
    const h0 = tlHeight;
    const move = (ev: PointerEvent) => (tlHeight = Math.max(160, Math.min(520, h0 - (ev.clientY - y0))));
    const up = () => {
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  }
  const windowOptions = $derived(windows.map((w) => ({ value: String(w.id), label: w.name })));
  const firstHotkeys = $derived((win?.buttons ?? []).map((b) => b.hotkey).filter((h): h is string => Boolean(h)));
</script>

<div class="flex flex-none flex-col gap-2 p-3" style="height: calc(100vh - 56px)">
  {#if pageState === 'error'}
    <div class="grid flex-1 place-items-center" data-state="error">
      <ErrorState message="Couldn't open this session." onretry={load} />
    </div>
  {:else if pageState === 'loading' || !match}
    <div class="flex min-h-0 flex-1 gap-3" aria-busy="true">
      <div class="flex-1"><Skeleton height={360} /></div>
      <div class="grid w-[360px] grid-cols-3 gap-1.5">{#each Array(12) as _, i (i)}<Skeleton height={52} />{/each}</div>
    </div>
    <h1 class="sr-only">Loading session</h1>
  {:else}
    <div class="flex h-9 flex-none items-center gap-3">
      <h1 class="truncate font-display text-base font-semibold">{matchTitle(match)}</h1>
      <span class="text-xs text-ink-3">{match.kind === 'sim' ? 'Simulator' : 'Video'}</span>
      <div class="flex-1"></div>
      {#if match.kind === 'sim'}
        <a href="/sessions/{id}/analyze?tab=score" onclick={link} class="u-btn u-btn-secondary h-8 px-3">Check my coding</a>
      {/if}
    </div>

    <div class="flex min-h-0 flex-1 gap-3">
      <section class="u-card flex min-w-0 flex-1 flex-col p-2" aria-label="Footage">
        <div class="mx-auto flex h-full w-full flex-col" style="max-width: calc((100vh - 56px - {tlHeight}px - 150px) * 16 / 9)">
          <Player
            {transport}
            matchId={match.id}
            kind={match.kind}
            durationMs={match.duration_ms}
            periods={match.periods}
            home={match.kind === 'sim' ? match.name : 'Home'}
            away={match.opponent || 'Away'}
            onduration={reportDuration}
            onprev={() => jump(-1)}
            onnext={() => jump(1)}
            onhelp={() => (help = true)}
          />
        </div>
      </section>

      <aside class="u-card flex w-[360px] flex-none flex-col overflow-hidden" aria-label="Code window">
        <div class="flex items-center gap-2 border-b border-line px-3 py-2">
          {#if windows.length}
            <label class="sr-only" for="win-select">Code window</label>
            <select id="win-select" class="u-input u-select h-8 min-w-0 flex-1 font-semibold" value={String(win?.id ?? '')} onchange={(e) => switchWindow(Number((e.currentTarget as HTMLSelectElement).value))}>
              {#each windowOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
            </select>
            <a href="/code-windows?id={win?.id ?? ''}" onclick={link} class="text-xs text-ink-2 hover:text-ink">Edit</a>
          {/if}
        </div>
        <div class="min-h-0 flex-1 overflow-auto px-3 pb-3">
          {#if !windows.length}
            <EmptyState message="No code window yet">
              {#snippet action()}<Button variant="primary" onclick={() => router.go('/code-windows?new=1')}>Create code window</Button>{/snippet}
            </EmptyState>
          {:else if winError}
            <div data-state="error"><ErrorState compact message="Couldn't load the code window." onretry={() => loadWindow(match?.code_window_id ?? windows[0]?.id ?? null)} /></div>
          {:else if !win}
            <div class="grid grid-cols-3 gap-1.5 pt-3" aria-busy="true">{#each Array(12) as _, i (i)}<Skeleton height={52} />{/each}</div>
          {:else}
            <CodeGrid {win} {counts} {running} {pending} {flash} {shake} {activeLabels} now={transport.time} onpress={press} />
          {/if}
        </div>
      </aside>
    </div>

    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (focusable separator is a widget) -->
    <div
      role="separator"
      aria-orientation="horizontal"
      aria-label="Resize timeline"
      aria-valuenow={tlHeight}
      aria-valuemin={160}
      aria-valuemax={520}
      tabindex="0"
      class="h-1.5 flex-none cursor-row-resize rounded-full hover:bg-line-strong focus-visible:bg-focus"
      onkeydown={splitKey}
      onpointerdown={splitDrag}
    ></div>

    <div class="flex-none" style="height: {tlHeight}px">
      <Timeline
        {instances}
        {lanes}
        {transport}
        duration={duration ?? 0}
        status={tlState}
        hotkeys={firstHotkeys}
        bind:selectedId
        highlightId={lastCreated}
        ontrim={(i, s, e) => trim(i, s, e)}
        ondelete={(i) => void remove(i)}
        onmanual={manual}
        onretry={loadInstances}
        onescape={() => document.querySelector<HTMLElement>('[aria-label="Play"],[aria-label="Pause"]')?.focus()}
        {announce}
      />
    </div>
  {/if}
  <div class="sr-only" aria-live="polite" role="status">{live}</div>
</div>

<ShortcutsModal open={help} onclose={() => (help = false)} hotkeys={[...hotkeyMap].map(([key, b]) => ({ key, name: b.name }))} />
