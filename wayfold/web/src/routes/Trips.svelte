<script lang="ts">
  import { link, router } from '../lib/router.svelte';
  import { Resource } from '../lib/stores/resource.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { tripContext } from '../lib/stores/trip.svelte';
  import { wf } from '../lib/api/wayfold';
  import { ApiError, reason } from '../lib/api/client';
  import type { Mode, Pace, TripSummary } from '../lib/api/types';
  import { dateRange, dateRangeLong, plural, relative } from '../lib/format';
  import { memberBg, memberShape } from '../lib/visual';
  import { isTyping } from '../lib/components/rowNav';
  import Button from '../lib/components/Button.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Input from '../lib/components/Input.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Kbd from '../lib/components/Kbd.svelte';

  const trips = new Resource<TripSummary[]>(() => wf.trips());
  $effect(() => {
    void trips.load();
  });

  // ---- create
  let createOpen = $state(false);
  let title = $state('');
  let start = $state(new Date().toISOString().slice(0, 10));
  let days = $state('3');
  let pace = $state<Pace>('balanced');
  let mode = $state<Mode>('walk');
  let budget = $state('200');
  let creating = $state(false);
  let errors = $state<Record<string, string | null>>({});

  function openCreate() {
    title = '';
    errors = {};
    createOpen = true;
  }
  async function create(e: SubmitEvent) {
    e.preventDefault();
    const d = Number(days);
    const b = Math.round(Number(budget) * 100);
    errors = {
      title: title.trim() ? null : 'Enter a title.',
      days: Number.isInteger(d) && d >= 1 && d <= 7 ? null : 'Days must be 1 to 7.',
      budget: Number.isFinite(b) && b >= 0 ? null : 'Enter a daily budget in dollars.',
      start: /^\d{4}-\d{2}-\d{2}$/.test(start) ? null : 'Pick a start date.',
    };
    if (Object.values(errors).some(Boolean)) return;
    creating = true;
    try {
      const t = await wf.createTrip({ title: title.trim(), start_date: start, days: d, pace, mode, daily_budget_cents: b });
      createOpen = false;
      toasts.success('Trip created');
      router.go(`/trips/${t.id}`);
    } catch (err) {
      if (err instanceof ApiError && err.status === 422) {
        errors = { title: err.fieldErrors('title')[0] ?? null, days: err.fieldErrors('days')[0] ?? null, budget: err.fieldErrors('daily_budget_cents')[0] ?? null, start: err.fieldErrors('start_date')[0] ?? null };
      }
      toasts.error(`Trip not created. ${reason(err)}`);
    } finally {
      creating = false;
    }
  }

  // ---- delete
  let menuFor = $state<number | null>(null);
  let deleting = $state<TripSummary | null>(null);
  let busy = $state(false);
  async function doDelete() {
    const t = deleting;
    if (!t) return;
    busy = true;
    try {
      await wf.deleteTrip(t.id);
      tripContext.forget(t.id);
      trips.set((trips.data ?? []).filter((x) => x.id !== t.id));
      toasts.success(`Deleted ${t.title}.`);
      deleting = null;
    } catch (err) {
      toasts.error(`Trip not deleted. ${reason(err)}`);
    } finally {
      busy = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'n' && !e.metaKey && !e.ctrlKey && !e.altKey && !isTyping(e) && !document.querySelector('[aria-modal="true"]')) {
      e.preventDefault();
      openCreate();
    }
  }
  function cardLabel(t: TripSummary) {
    const c = t.conflict_count == null ? 'not checked' : t.conflict_count === 0 ? 'no conflicts' : plural(t.conflict_count, 'conflict');
    return `${t.title}, ${dateRangeLong(t.start_date, t.end_date)}, ${plural(t.members.length, 'traveler')}, ${c}`;
  }
</script>

<svelte:window {onkeydown} onclick={(e) => { if (menuFor != null && !(e.target as Element).closest('[data-trip-menu]')) menuFor = null; }} />

<div class="mx-auto w-full max-w-6xl px-6 py-8">
  <div class="mb-6 flex items-center gap-4">
    <h1 class="text-2xl">Trips</h1>
    <span class="flex-1"></span>
    <Button variant="primary" onclick={openCreate} aria-keyshortcuts="N">New trip <Kbd>N</Kbd></Button>
  </div>

  {#if trips.error}
    <ErrorState title="Trips could not be loaded" message="Check your connection and try again." onretry={() => trips.load()} />
  {:else if trips.loading && !trips.data}
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(20rem,1fr))] gap-4" aria-busy="true" aria-label="Loading trips">
      {#each [0, 1, 2] as i (i)}
        <li class="u-card grid gap-3 p-4"><Skeleton width="60%" height={18} /><Skeleton width="40%" /><Skeleton width="80%" /></li>
      {/each}
    </ul>
  {:else if trips.data && trips.data.length === 0}
    <EmptyState title="No trips yet" message="Create a trip, add your party, then fold a plan.">
      {#snippet action()}<Button variant="primary" onclick={openCreate}>New trip</Button>{/snippet}
    </EmptyState>
  {:else if trips.data}
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(20rem,1fr))] gap-4" aria-label="Your trips">
      {#each trips.data as t (t.id)}
        <li class="relative">
          <div class="u-card grid gap-2 p-4 pr-12 focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-focus hover:border-line-strong">
            <a
              href="/trips/{t.id}"
              onclick={link}
              class="font-serif text-lg font-semibold outline-none after:absolute after:inset-0 after:rounded-md after:content-['']"
              >{t.title}<span class="sr-only">{cardLabel(t).slice(t.title.length)}</span></a
            >
            <span class="num text-ink-2">{dateRange(t.start_date, t.end_date)} · {plural(t.days, 'day')}</span>
            <span class="flex items-center gap-1">
              {#each t.members.slice(0, 5) as m (m.id)}
                <span class="grid h-6 w-6 place-items-center text-2xs font-bold text-ink-inverse {memberBg(m.color_index)} {memberShape(m.color_index)}" title={m.name}>{m.name.slice(0, 1)}</span>
              {/each}
              {#if t.members.length > 5}<span class="text-xs text-ink-2">+{t.members.length - 5}</span>{/if}
              {#if t.members.length === 0}<span class="text-xs text-ink-3">No travelers yet</span>{/if}
            </span>
            <span class="flex flex-wrap items-center gap-2">
              <span class="num text-ink-2">{plural(t.stop_count, 'stop')}</span>
              {#if t.conflict_count == null}
                <Badge>Not checked</Badge>
              {:else if t.conflict_count === 0}
                <Badge tone="ok">No conflicts</Badge>
              {:else}
                <Badge tone="warn" dot>{plural(t.conflict_count, 'conflict')}</Badge>
              {/if}
            </span>
            <span class="text-xs text-ink-3">{t.stay_name ? `Stay: ${t.stay_name}` : 'No stay chosen'} · edited {relative(t.updated_at)}</span>
          </div>
          <div class="absolute right-2 top-2 z-10" data-trip-menu>
            <button
              type="button"
              class="u-btn u-btn-ghost h-8 w-8"
              aria-haspopup="menu"
              aria-expanded={menuFor === t.id}
              aria-label="More actions for {t.title}"
              onclick={() => (menuFor = menuFor === t.id ? null : t.id)}>⋯</button
            >
            {#if menuFor === t.id}
              <div role="menu" aria-label="Trip actions" class="absolute right-0 top-9 z-10 w-40 rounded-md border border-line bg-surface p-1 shadow-[var(--shadow-2)]">
                <button
                  role="menuitem"
                  type="button"
                  class="w-full rounded-sm px-2.5 py-1.5 text-left text-danger-ink hover:bg-surface-2"
                  onclick={() => {
                    menuFor = null;
                    deleting = t;
                  }}>Delete trip</button
                >
              </div>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<Modal open={createOpen} title="New trip" onclose={() => (createOpen = false)} width={460}>
  <form id="create-trip" class="grid gap-3" onsubmit={create} novalidate>
    <Input label="Title" bind:value={title} error={errors.title} required />
    <div class="grid grid-cols-2 gap-3">
      <Input label="Start date" type="date" bind:value={start} error={errors.start} />
      <Input label="Days" numeric inputmode="numeric" bind:value={days} helper="1 to 7" error={errors.days} />
    </div>
    <Segmented label="Pace" options={[{ value: 'relaxed', label: 'Relaxed' }, { value: 'balanced', label: 'Balanced' }, { value: 'packed', label: 'Packed' }]} bind:value={pace} />
    <Segmented label="Mode" options={[{ value: 'walk', label: 'Walk' }, { value: 'transit', label: 'Transit' }]} bind:value={mode} />
    <Input label="Daily budget" unit="$" numeric inputmode="decimal" bind:value={budget} helper="Per traveler, per day" error={errors.budget} />
  </form>
  {#snippet footer()}
    <Button onclick={() => (createOpen = false)}>Cancel</Button>
    <Button variant="primary" type="submit" form="create-trip" loading={creating}>Create trip</Button>
  {/snippet}
</Modal>

<ConfirmDialog
  open={deleting != null}
  title="Delete '{deleting?.title ?? ''}'?"
  message="This removes its plan and party. You cannot undo this."
  confirmLabel="Delete trip"
  danger
  {busy}
  onconfirm={doDelete}
  oncancel={() => (deleting = null)}
/>
