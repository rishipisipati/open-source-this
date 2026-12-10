<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import type { ClassLive, LiveCard, SimulatorStatus, StudentStepLog } from '../lib/api/types';
  import { classes } from '../lib/stores/classes.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { int, minutes, time } from '../lib/format';
  import Button from '../lib/components/Button.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import ClassSelect from '../lib/components/ClassSelect.svelte';

  type Filter = 'all' | 'struggling' | 'idle';
  const POLL_MS = 3000;

  let live = $state<ClassLive | null>(null);
  let loadError = $state(false);
  let sim = $state<SimulatorStatus | null>(null);
  let simBusy = $state(false);
  let filter = $state<Filter>('all');
  let countMsg = $state('');
  let open = $state<LiveCard | null>(null);
  let log = $state<StudentStepLog | null>(null);
  let logError = $state(false);
  let cardEls: HTMLButtonElement[] = $state([]);
  let failures = 0;
  let pausedToast = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;

  const cards = $derived((live?.cards ?? []).filter((c) => filter === 'all' || c.flag === filter));

  async function poll(first = false) {
    const id = classes.selected;
    clearTimeout(timer);
    if (id == null) return;
    const my = ++seq;
    try {
      const d = await unwrap(api.GET('/api/classes/{classId}/live', { params: { path: { classId: id } } }));
      if (my !== seq) return;
      const before = live?.counts.struggling;
      live = d;
      loadError = false;
      failures = 0;
      pausedToast = false;
      if (before !== undefined && before !== d.counts.struggling) {
        countMsg = `${d.counts.struggling} ${d.counts.struggling === 1 ? 'student' : 'students'} struggling`;
      }
    } catch {
      if (my !== seq) return;
      if (first || !live) loadError = true;
      else if (++failures >= 3 && !pausedToast) {
        pausedToast = true;
        toasts.warn('Updates paused. Retrying every 3 seconds.');
      }
    }
    schedule();
  }
  function schedule() {
    clearTimeout(timer);
    if (document.visibilityState === 'visible' && !loadError) timer = setTimeout(() => void poll(), POLL_MS);
  }
  function onVisibility() {
    if (document.visibilityState === 'visible') void poll();
    else clearTimeout(timer);
  }

  async function loadSim(id: number) {
    try {
      sim = await unwrap(api.GET('/api/classes/{classId}/simulator', { params: { path: { classId: id } } }));
    } catch {
      sim = null;
    }
  }
  async function toggleSim() {
    const id = classes.selected;
    if (id == null || simBusy) return;
    const running = !(sim?.running ?? false);
    simBusy = true;
    try {
      sim = await unwrap(api.PUT('/api/classes/{classId}/simulator', { params: { path: { classId: id } }, body: { running } }));
      toasts.success(running ? 'Simulator started.' : 'Simulator stopped.');
      void poll();
    } catch (e) {
      toasts.error(e instanceof ApiError && e.status === 409 ? 'This class has no simulated students.' : 'Simulator did not respond. Try again.');
    } finally {
      simBusy = false;
    }
  }

  async function start(id: number) {
    live = null;
    loadError = false;
    open = null;
    countMsg = '';
    void loadSim(id);
    await poll(true);
  }

  onMount(() => {
    void classes.load();
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      clearTimeout(timer);
      seq++;
      document.removeEventListener('visibilitychange', onVisibility);
    };
  });
  $effect(() => {
    const id = classes.selected;
    if (id != null) void start(id);
  });

  async function openCard(c: LiveCard) {
    open = c;
    log = null;
    logError = false;
    const id = classes.selected;
    if (id == null) return;
    try {
      const l = await unwrap(
        api.GET('/api/classes/{classId}/students/{studentId}/steps', { params: { path: { classId: id, studentId: c.student.id }, query: { limit: 50 } } }),
      );
      if (open?.student.id === c.student.id) log = l;
    } catch {
      if (open?.student.id === c.student.id) logError = true;
    }
  }

  // Arrow keys move between cards: left/right by one, up/down by one visual row.
  function onGridKey(e: KeyboardEvent, i: number) {
    const els = cardEls.filter(Boolean);
    const cols = Math.max(1, els.filter((el) => el.offsetTop === els[0]?.offsetTop).length);
    const j = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : e.key === 'ArrowDown' ? i + cols : e.key === 'ArrowUp' ? i - cols : e.key === 'Home' ? 0 : e.key === 'End' ? els.length - 1 : -2;
    if (j === -2) return;
    e.preventDefault();
    els[Math.max(0, Math.min(els.length - 1, j))]?.focus();
  }

  function onWindowKey(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || open) return;
    const f = ({ '1': 'all', '2': 'struggling', '3': 'idle' } as const)[e.key as '1' | '2' | '3'];
    if (f) {
      e.preventDefault();
      filter = f;
    }
  }

  async function showAll() {
    filter = 'all';
    await tick();
    cardEls[0]?.focus();
  }
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-6 py-8">
  <div class="flex flex-wrap items-center gap-4">
    <h1 class="text-xl font-semibold">Class live</h1>
    <ClassSelect />
    {#if live}
      <Segmented
        label="Filter students"
        bind:value={filter}
        options={[
          { value: 'all', label: `All ${live.counts.all}` },
          { value: 'struggling', label: `Struggling ${live.counts.struggling}` },
          { value: 'idle', label: `Idle ${live.counts.idle}` },
        ]}
      />
    {/if}
    <div class="flex-1"></div>
    {#if sim}
      <Button onclick={toggleSim} loading={simBusy}>{sim.running ? 'Stop simulator' : 'Start simulator'}</Button>
    {/if}
  </div>
  <div class="sr-only" role="status">{countMsg}</div>

  {#if classes.error}
    <ErrorState title="Class view did not load" message="The server did not answer. Try again." onretry={() => classes.load()} />
  {:else if classes.loaded && classes.list.length === 0}
    <div class="u-card"><EmptyState title="No classes yet" message="Classes are set up on the server. Once one exists it shows up here." /></div>
  {:else if loadError}
    <ErrorState title="Class view did not load" message="The server did not answer. Try again." onretry={() => classes.selected != null && start(classes.selected)} />
  {:else if !live}
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4" aria-busy="true" aria-label="Loading students">
      {#each Array.from({ length: 12 }, (_, i) => i) as i (i)}
        <li class="u-card flex flex-col gap-3 p-4" aria-hidden="true"><Skeleton width="55%" /><Skeleton width="85%" /><Skeleton width="40%" /></li>
      {/each}
    </ul>
  {:else if live.cards.length === 0}
    <div class="u-card">
      <EmptyState
        title="Nobody is working right now"
        message="Students show up here when they open a problem. Start the simulator to see a sample class."
      >
        {#snippet action()}<Button variant="primary" onclick={toggleSim} loading={simBusy}>Start simulator</Button>{/snippet}
      </EmptyState>
    </div>
  {:else if cards.length === 0}
    <div class="u-card">
      <EmptyState title="No students match" message="Change the filter to see everyone.">
        {#snippet action()}<Button onclick={showAll}>Show all students</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4" aria-label="Students working now" aria-live="off">
      {#each cards as c, i (c.student.id)}
        <li>
          <button
            bind:this={cardEls[i]}
            type="button"
            class="flex h-full w-full flex-col gap-2 rounded-lg border bg-surface p-4 text-left transition-colors hover:bg-surface-2 {c.flag === 'none' ? 'border-line' : 'border-warn'}"
            onclick={() => openCard(c)}
            onkeydown={(e) => onGridKey(e, i)}
          >
            <span class="flex items-center justify-between gap-2">
              <span class="truncate text-sm font-semibold text-ink">{c.student.name}<span class="sr-only">,</span></span>
              {#if c.flag === 'struggling'}<Badge tone="warn">Struggling</Badge>
              {:else if c.flag === 'idle'}<Badge tone="idle">Idle {minutes(c.idle_seconds)}</Badge>
              {:else if c.solved}<span class="text-xs text-ok-ink">✓ Solved</span>{/if}
            </span>
            <span class="text-xs text-ink-2">{#if c.flag !== 'none'}<span class="sr-only">,</span>{/if} {c.workspace.name}<span class="sr-only">,</span></span>
            <span class="num truncate text-sm text-ink">{c.equation.display}</span>
            <span class="flex gap-4 text-xs text-ink-2">
              <span>Steps <span class="num text-ink">{int(c.steps)}</span></span>
              <span>Errors <span class="num {c.errors > 0 ? 'text-danger-ink' : 'text-ink'}">{int(c.errors)}</span></span>
            </span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<Drawer open={open != null} title={open ? `${open.student.name}, ${open.workspace.name}` : ''} width={560} onclose={() => (open = null)}>
  {#if logError}
    <ErrorState title="Step log did not load" message="The server did not answer. Try again." onretry={() => open && openCard(open)} />
  {:else}
    <table class="u-table" aria-busy={log == null ? 'true' : undefined}>
      <caption class="sr-only">Recent steps, newest first</caption>
      <thead><tr><th scope="col">Time</th><th scope="col">Line</th><th scope="col">Verdict</th><th scope="col">Explanation</th></tr></thead>
      <tbody>
        {#if log == null}
          <SkeletonRows rows={6} cols={4} />
        {:else if log.items.length === 0}
          <tr><td colspan="4" class="text-ink-2">No steps yet.</td></tr>
        {:else}
          {#each log.items as it (it.id)}
            <tr>
              <td class="num py-2 align-top text-xs text-ink-2">{time(it.at)}</td>
              <td class="num py-2 align-top">{it.display}</td>
              <td class="py-2 align-top whitespace-nowrap">
                {#if it.kind === 'hint'}<span class="text-ink-2">Hint {it.hint_level ?? ''}</span>
                {:else if it.verdict === 'accepted'}<span class="text-ok-ink">✓ Accepted</span>
                {:else}<span class="text-danger-ink">✗ Not accepted</span>{/if}
              </td>
              <td class="py-2 align-top">
                {#if it.verdict === 'rejected'}
                  {#if it.message}<p>{it.message}</p>{/if}
                  {#if it.explain_text}<p class="num mt-1 text-xs text-ink-2">{it.explain_text}</p>{/if}
                {:else}
                  <span class="text-ink-2">{it.step_name ?? ''}</span>
                {/if}
              </td>
            </tr>
          {/each}
        {/if}
      </tbody>
    </table>
  {/if}
  {#snippet footer()}<Button onclick={() => (open = null)}>Close</Button>{/snippet}
</Drawer>
