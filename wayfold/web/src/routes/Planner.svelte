<script lang="ts">
  import { onDestroy } from 'svelte';
  import { link, router } from '../lib/router.svelte';
  import { pathTripId } from './index';
  import { reason, ApiError } from '../lib/api/client';
  import type { Conflict } from '../lib/api/types';
  import { catalog, tripContext } from '../lib/stores/trip.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { draft } from '../lib/planner/draft.svelte';
  import type { Pos } from '../lib/planner/draft.svelte';
  import PlannerMap, { type MapPin } from '../lib/planner/PlannerMap.svelte';
  import DayTimeline, { type StopInfo } from '../lib/planner/DayTimeline.svelte';
  import SatisfactionBars from '../lib/components/SatisfactionBars.svelte';
  import ConflictList from '../lib/components/ConflictList.svelte';
  import Button from '../lib/components/Button.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import Tabs from '../lib/components/Tabs.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { dateRange, dollars, km, plural, relative } from '../lib/format';
  import { memberBg, memberShape } from '../lib/visual';

  const tripId = $derived(pathTripId(router.path));
  const trip = $derived(tripContext.trip && tripContext.trip.id === tripId ? tripContext.trip : null);

  $effect(() => {
    void catalog.loadMap();
    void catalog.loadPlaces();
  });
  $effect(() => {
    if (trip) void draft.ensure(trip.id, trip.days);
  });

  const ready = $derived(trip != null && draft.tripId === trip.id && draft.loadState === 'ready');
  const ev = $derived(ready ? draft.evaluation : null);
  const pending = $derived(draft.evalStatus === 'pending');
  const failed = $derived(draft.evalStatus === 'failed');

  let selectedDay = $state(0);
  let selectedPlaceId = $state<number | null>(null);
  let selectedConflict = $state<number | null>(null);
  let allDays = $state(false);
  let focusRequest = $state(0);
  let liveMsg = $state('');
  let evalMsg = $state('');
  let width = $state(1440);
  let intentOpen = $state(false);
  let mobileTab = $state<'map' | 'days'>('map');
  let helpOpen = $state(false);
  let confirmFold = $state(false);
  let leaveTo = $state<string | null>(null);
  let timelineRem = $state(17);
  let now = $state(Date.now());
  const tickTimer = setInterval(() => (now = Date.now()), 30_000);
  onDestroy(() => clearInterval(tickTimer));

  function info(id: number): StopInfo {
    const p = catalog.byId.get(id);
    if (p) return { name: p.name, kind: p.kind, duration_min: p.duration_min };
    const b = draft.briefs[id];
    return b ? { name: b.name, kind: b.kind, duration_min: null } : { name: `Place ${id}`, kind: 'sight', duration_min: null };
  }
  const pins = $derived.by<MapPin[]>(() => {
    if (!ready) return [];
    return draft.layout.days.flatMap((d, day) =>
      d.stops.flatMap((s, index) => {
        const p = catalog.byId.get(s.place_id) ?? draft.briefs[s.place_id];
        if (!p) return [];
        const st = ev?.days.find((x) => x.day_index === day)?.stops.find((x) => x.place.id === s.place_id);
        return [{ placeId: s.place_id, day, index, name: p.name, kind: p.kind, x: p.x_m, y: p.y_m, arrive: st?.arrive_min ?? null }];
      }),
    );
  });

  function announce(m: string) {
    liveMsg = '';
    queueMicrotask(() => (liveMsg = m));
  }

  // evaluation announcements (polite), built from the RESPONSE
  let lastSeq = 0;
  $effect(() => {
    const seq = draft.evalSeq;
    if (seq === lastSeq || !ev || !trip) return;
    const first = lastSeq === 0;
    lastSeq = seq;
    if (first) return;
    const n = ev.conflicts.length;
    const least = trip.members.find((m) => m.id === ev.least_happy_member_id);
    const score = ev.satisfaction.find((s) => s.member_id === least?.id)?.score;
    evalMsg = `Plan checked. ${n === 0 ? 'No conflicts' : plural(n, 'conflict')}${least && score != null ? `, least happy traveler ${least.name} at ${score}` : ''}.`;
  });
  $effect(() => {
    if (draft.evalSlow) evalMsg = 'Checking plan.';
  });

  // ------------------------------------------------------------------ actions
  function onmove(from: Pos, to: Pos) {
    return draft.move(from, to);
  }
  function onremove(p: Pos) {
    const s = draft.stopAt(p);
    if (!s) return;
    const name = info(s.place_id).name;
    draft.remove(p);
    if (selectedPlaceId === s.place_id) selectedPlaceId = null;
    announce(`Removed ${name} from Day ${p.day + 1}.`);
    toasts.info(`Removed ${name}.`, { label: 'Undo', run: () => draft.undo() });
  }
  function selectStop(id: number) {
    selectedPlaceId = id;
    const p = draft.find(id);
    if (p) selectedDay = p.day;
    document.querySelector<HTMLElement>(`[data-card="${id}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  function onconflict(c: Conflict, i?: number) {
    selectedConflict = i ?? ev?.conflicts.indexOf(c) ?? null;
    if (c.place_id != null) selectStop(c.place_id);
    else if (c.day_index != null) selectedDay = c.day_index;
  }

  async function fold(confirmed = false) {
    if (!ready || draft.folding) return;
    if (draft.dirty && !confirmed) {
      confirmFold = true;
      return;
    }
    confirmFold = false;
    try {
      const r = await draft.fold();
      const relaxed = r.relaxed.map((x) => x.title.toLowerCase()).join(', ');
      toasts.success(relaxed ? `Draft folded. Relaxed: ${relaxed}.` : 'Draft folded. All constraints met.');
      announce('Draft folded. Unsaved changes.');
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) toasts.error('No feasible plan with these settings. Raise the budget or the pace on Party.');
      else toasts.error(reason(e));
    }
  }
  async function save(overwrite = false) {
    if (!ready || (!draft.dirty && !overwrite)) return;
    try {
      if (await draft.save(overwrite)) {
        toasts.success('Plan saved.');
        void tripContext.load();
      }
    } catch (e) {
      toasts.error(`Plan not saved. ${reason(e)}`);
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (!ready || e.defaultPrevented || document.querySelector('[aria-modal="true"]')) return;
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void save();
      return;
    }
    if (isTyping(e)) return;
    if (mod && e.key.toLowerCase() === 'z') {
      if (draft.undo()) {
        e.preventDefault();
        announce('Undone.');
      }
      return;
    }
    if (mod || e.altKey) return;
    if (e.key === 'f' || e.key === 'F') {
      e.preventDefault();
      void fold();
    } else if ((e.key === '[' || e.key === ']') && trip) {
      e.preventDefault();
      selectedDay = Math.max(0, Math.min(trip.days - 1, selectedDay + (e.key === '[' ? -1 : 1)));
      announce(`Day ${selectedDay + 1} selected.`);
    } else if (e.key === '?') {
      helpOpen = true;
    } else if (e.key === 'Escape' && selectedPlaceId != null) {
      selectedPlaceId = null;
    }
  }

  // dirty guard: leaving the trip's screens with unsaved edits asks first (Discover/Party share the draft)
  $effect(() => {
    const id = tripId;
    router.guard = (to) => {
      if (!draft.dirty || pathTripId(to.split('?')[0] ?? '') === id) return true;
      leaveTo = to;
      return false;
    };
    return () => {
      router.guard = null;
    };
  });
  function beforeunload(e: BeforeUnloadEvent) {
    if (draft.dirty) e.preventDefault();
  }

  // timeline height handle (12rem .. 50% of the stage)
  let stage: HTMLElement | null = $state(null);
  function resizeTo(rem: number) {
    const max = (stage?.clientHeight ?? 800) / 2 / 16;
    timelineRem = Math.max(12, Math.min(max, rem));
  }
  function onhandle(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => {
      const r = stage?.getBoundingClientRect();
      if (r) resizeTo((r.bottom - m.clientY) / 16);
    };
    const up = () => {
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  }

  const checked = $derived(draft.checkedAt ? (now - draft.checkedAt < 60_000 ? 'just now' : relative(new Date(draft.checkedAt))) : '');
  const wide = $derived(width >= 1024);
  const narrow = $derived(width < 720);
</script>

<svelte:window {onkeydown} onbeforeunload={beforeunload} bind:innerWidth={width} />

{#snippet intent()}
  {#if trip}
    <div>
      <p class="text-2xs font-semibold uppercase tracking-[0.08em] text-ink-3">Trip · {plural(trip.days, 'day')} · {trip.pace} pace</p>
      <h1 class="text-xl">{trip.title}</h1>
      <p class="num mt-0.5 text-ink-2">{dateRange(trip.start_date, trip.end_date)} · {dollars(trip.daily_budget_cents)}/day · {trip.mode}</p>
    </div>
    <section aria-labelledby="party-h">
      <h2 id="party-h" class="mb-1.5 font-sans text-2xs font-semibold uppercase tracking-[0.08em] text-ink-3">Party</h2>
      <div class="flex flex-wrap items-center gap-2">
        {#each trip.members as m (m.id)}
          <span class="inline-flex items-center gap-1.5 rounded-pill border border-line bg-surface-2 py-0.5 pl-0.5 pr-2.5">
            <span class="grid h-5 w-5 place-items-center text-2xs font-bold text-ink-inverse {memberBg(m.color_index)} {memberShape(m.color_index)}" aria-hidden="true">{m.name.slice(0, 1)}</span>{m.name}
          </span>
        {:else}
          <span class="text-ink-3">No travelers yet.</span>
        {/each}
        <a href="/trips/{trip.id}/party" onclick={link} class="text-xs font-medium text-accent-ink underline">Edit party</a>
      </div>
    </section>
    <section aria-labelledby="intent-h">
      <h2 id="intent-h" class="mb-1.5 font-sans text-2xs font-semibold uppercase tracking-[0.08em] text-ink-3">Shared intent</h2>
      <ul class="flex flex-wrap gap-1.5">
        {#each trip.intent as t (t.tag)}
          <li class="rounded-pill border px-2.5 {t.weight >= 2 ? 'border-accent bg-accent-soft font-semibold text-accent-ink' : 'border-line-strong bg-surface text-ink-2'}">{t.tag} <span class="num">{t.weight}</span></li>
        {:else}
          <li class="text-ink-3">No interests set.</li>
        {/each}
      </ul>
    </section>
    <section aria-labelledby="sat-h">
      <h2 id="sat-h" class="mb-2 font-sans text-2xs font-semibold uppercase tracking-[0.08em] text-ink-3">Satisfaction</h2>
      <SatisfactionBars members={trip.members} evaluation={ev} pending={pending || failed} empty={draft.stopCount === 0} />
    </section>
    <ConflictList conflicts={ev?.conflicts ?? []} selected={selectedConflict} onselect={onconflict} pending={pending || failed} />
    <p class="flex gap-3 text-xs">
      <a href="/trips/{trip.id}/party" onclick={link} class="font-medium text-accent-ink underline">Edit settings</a>
      <a href="/trips/{trip.id}/discover" onclick={link} class="font-medium text-accent-ink underline">Open Discover</a>
    </p>
  {/if}
{/snippet}

{#snippet mapArea()}
  <PlannerMap
    map={catalog.map}
    error={catalog.mapError}
    onretry={() => catalog.loadMap(true)}
    {pins}
    evaluation={ev}
    stay={ev?.stay ?? null}
    days={trip?.days ?? 1}
    {selectedDay}
    {selectedPlaceId}
    {allDays}
    dimmed={failed}
    onselect={selectStop}
    {focusRequest}
  />
{/snippet}

{#snippet timeline()}
  <div class="flex h-full min-h-0 flex-col border-t border-line-strong bg-surface-2">
    <div class="flex h-11 flex-none items-center gap-3 border-b border-line bg-surface px-3" role="toolbar" aria-label="Plan">
      <Button onclick={() => fold()} loading={draft.folding} disabled={!ready} aria-keyshortcuts="F">
        {draft.folding ? 'Folding...' : 'Fold'} <Kbd>F</Kbd>
      </Button>
      <Button variant="primary" onclick={() => save()} loading={draft.saving} disabled={!ready || !draft.dirty} aria-keyshortcuts="Control+S Meta+S">
        Save plan <Kbd>Ctrl S</Kbd>
      </Button>
      {#if draft.dirty}
        <span class="flex items-center gap-1.5 font-semibold text-warn-ink" data-testid="unsaved"><i class="h-2 w-2 rounded-full bg-warn" aria-hidden="true"></i>Unsaved changes</span>
      {/if}
      <Button variant="ghost" size="sm" icon onclick={() => (helpOpen = true)} aria-label="Keyboard shortcuts">?</Button>
      <span class="flex-1"></span>
      <span role="status" aria-live="polite" class="flex items-center gap-1.5 text-ink-2" data-testid="eval-status" data-eval={draft.evalStatus}>
        {#if !ready}
          &nbsp;
        {:else if pending}
          <Spinner size={14} /> Checking plan...
        {:else if failed}
          <span class="text-danger-ink">Could not check this plan.</span>
          <button type="button" class="font-semibold text-danger-ink underline" onclick={() => draft.retry()}>Retry</button>
        {:else if ev}
          {#if ev.conflicts.length === 0}
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" class="text-ok" aria-hidden="true"><path d="M3 8.5l3 3 7-7" /></svg>
            Checked {checked} · <span class="text-ok-ink">No conflicts</span>
          {:else}
            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M3 8.5l3 3 7-7" /></svg>
            Checked {checked} · <b class="text-ink">{plural(ev.conflicts.length, 'conflict')}</b>
          {/if}
        {/if}
      </span>
      {#if ev}
        <span class="num text-ink-2 {failed ? 'opacity-60' : ''}" data-testid="totals">{dollars(ev.totals.spend_cents)} · {plural(ev.totals.stops, 'stop')} · {km(ev.totals.distance_m)}</span>
      {/if}
    </div>
    {#if draft.stale}
      <div role="alert" class="m-2 flex items-center gap-3 rounded-md border border-danger/40 bg-danger-soft px-4 py-2" data-state="error" data-testid="stale">
        <p class="flex-1">This trip changed elsewhere. Reload to see the latest, or save again to overwrite.</p>
        <Button size="sm" onclick={() => draft.reload()}>Reload</Button>
        <Button size="sm" variant="primary" onclick={() => save(true)}>Save again</Button>
      </div>
    {/if}
    {#if !ready}
      <div class="grid flex-1 gap-2 p-3" aria-busy="true" aria-label="Loading days">
        {#each [0, 1, 2] as i (i)}
          <div class="flex gap-3"><Skeleton width="8rem" height={56} /><Skeleton width="9.5rem" height={56} /><Skeleton width="9.5rem" height={56} /></div>
        {/each}
      </div>
    {:else if draft.stopCount === 0}
      <EmptyState compact title="No stops yet" message="Press F to fold a first draft, or add places from Discover.">
        {#snippet action()}
          <div class="flex gap-2">
            <Button variant="primary" onclick={() => fold()} loading={draft.folding}>Fold <Kbd>F</Kbd></Button>
            <Button onclick={() => router.go(`/trips/${trip?.id}/discover`)}>Open Discover</Button>
          </div>
        {/snippet}
      </EmptyState>
    {:else if trip}
      <DayTimeline
        layout={draft.layout}
        evaluation={ev}
        startDate={trip.start_date}
        {info}
        bind:selectedDay
        bind:selectedPlaceId
        dimmed={failed}
        {onmove}
        {onremove}
        onfocusmap={() => focusRequest++}
        onselectconflict={(c) => onconflict(c)}
        onalldays={() => (allDays = !allDays)}
        {announce}
      />
    {/if}
  </div>
{/snippet}

{#if tripContext.error && !trip}
  <div class="mx-auto w-full max-w-xl p-8">
    {#if tripContext.notFound}
      <h1 class="mb-3 text-2xl">Trip not found</h1>
      <ErrorState title="Trip not found" message="Go back to your trips and pick another.">
        {#snippet actions()}<Button size="sm" onclick={() => router.go('/')}>Back to trips</Button>{/snippet}
      </ErrorState>
    {:else}
      <h1 class="mb-3 text-2xl">Planner</h1>
      <ErrorState title="This trip could not be loaded" message="It may have been deleted, or the server is not responding." onretry={() => tripContext.load()}>
        {#snippet actions()}<Button size="sm" onclick={() => router.go('/')}>Back to trips</Button>{/snippet}
      </ErrorState>
    {/if}
  </div>
{:else if draft.loadState === 'error' && trip && draft.tripId === trip.id}
  <div class="mx-auto w-full max-w-xl p-8">
    <h1 class="mb-3 text-2xl">{trip.title}</h1>
    <ErrorState title="This trip could not be loaded" message="It may have been deleted, or the server is not responding." onretry={() => draft.reload()}>
      {#snippet actions()}<Button size="sm" onclick={() => router.go('/')}>Back to trips</Button>{/snippet}
    </ErrorState>
  </div>
{:else}
  <div class="grid flex-none grid-rows-[minmax(0,1fr)] overflow-hidden {wide ? 'grid-cols-[var(--size-intent-panel)_1fr]' : 'grid-cols-1'} h-[calc(100vh-3.5rem)]">
    {#if wide}
      <aside class="flex min-h-0 flex-col gap-4 overflow-y-auto border-r border-line bg-surface p-4" aria-label="Trip intent" aria-busy={!trip}>
        {#if trip}
          {@render intent()}
        {:else}
          <h1 class="sr-only">Planner</h1>
          <Skeleton width="50%" /><Skeleton height={24} /><Skeleton width="70%" /><Skeleton height={60} /><Skeleton height={80} />
        {/if}
      </aside>
    {/if}
    <section bind:this={stage} class="flex min-h-0 min-w-0 flex-col" aria-label="Plan">
      {#if !wide}
        <div class="flex items-center gap-2 border-b border-line bg-surface px-3 py-2">
          <Button size="sm" onclick={() => (intentOpen = true)}>Trip</Button>
          {#if trip}<h1 class="truncate text-lg">{trip.title}</h1>{:else}<h1 class="sr-only">Planner</h1>{/if}
          {#if narrow}<span class="flex-1"></span><Tabs label="Planner view" idPrefix="pv" tabs={[{ value: 'map', label: 'Map' }, { value: 'days', label: 'Days' }]} bind:value={mobileTab} />{/if}
        </div>
      {/if}
      {#if narrow}
        <div class="min-h-0 flex-1" role="tabpanel" id="pv-panel-{mobileTab}" aria-labelledby="pv-tab-{mobileTab}">
          {#if mobileTab === 'map'}{@render mapArea()}{:else}{@render timeline()}{/if}
        </div>
      {:else}
        <div class="min-h-0 flex-1">{@render mapArea()}</div>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (focusable separator = splitter widget) -->
        <div
          role="separator"
          aria-orientation="horizontal"
          aria-label="Resize timeline"
          aria-valuenow={Math.round(timelineRem)}
          aria-valuemin={12}
          aria-valuemax={50}
          tabindex="0"
          class="h-1.5 flex-none cursor-row-resize bg-line hover:bg-line-strong"
          onpointerdown={onhandle}
          onkeydown={(e) => {
            if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
              e.preventDefault();
              resizeTo(timelineRem + (e.key === 'ArrowUp' ? 1 : -1));
            }
          }}
        ></div>
        <div class="flex-none" style="height: {wide ? timelineRem : 14}rem">{@render timeline()}</div>
      {/if}
    </section>
  </div>
{/if}

{#if !wide}
  <Drawer open={intentOpen} title={trip?.title ?? 'Trip'} onclose={() => (intentOpen = false)} width={320}>
    <div class="flex flex-col gap-4">{@render intent()}</div>
  </Drawer>
{/if}

<div class="sr-only" aria-live="assertive" data-testid="announcer">{liveMsg}</div>
<div class="sr-only" role="status" data-testid="eval-announcer">{evalMsg}</div>

<ConfirmDialog
  open={confirmFold}
  title="Replace your edits?"
  message="Fold builds a new draft from your party's intent. Your unsaved changes will be lost."
  cancelLabel="Keep editing"
  confirmLabel="Fold"
  onconfirm={() => fold(true)}
  oncancel={() => (confirmFold = false)}
/>
<ConfirmDialog
  open={leaveTo != null}
  title="Leave without saving?"
  message="Your draft has unsaved changes."
  cancelLabel="Stay"
  confirmLabel="Leave"
  danger
  onconfirm={() => {
    const to = leaveTo;
    leaveTo = null;
    if (to) router.go(to, { force: true });
  }}
  oncancel={() => (leaveTo = null)}
/>
<Modal open={helpOpen} title="Keyboard shortcuts" onclose={() => (helpOpen = false)}>
  <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5">
    {#each [['F', 'Fold a new draft'], ['Ctrl S', 'Save plan'], ['← →', 'Move focus between stops'], ['↑ ↓', 'Focus the same position on another day'], ['Alt ← →', 'Move the stop within its day'], ['Alt ↑ ↓', 'Move the stop to the previous / next day'], ['[ ]', 'Move the stop to the end of the previous / next day (no stop focused: change day)'], ['Delete', 'Remove the stop (Ctrl Z undoes)'], ['Enter', 'Select and centre the map'], ['Esc', 'Clear selection'], ['g then t/p/d/y/l', 'Go to Trips, Planner, Discover, Party, Places']] as [k, d] (k)}
      <dt><Kbd>{k}</Kbd></dt>
      <dd class="text-ink-2">{d}</dd>
    {/each}
  </dl>
</Modal>
