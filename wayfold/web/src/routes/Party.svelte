<script lang="ts">
  import { untrack } from 'svelte';
  import { router } from '../lib/router.svelte';
  import { pathTripId } from './index';
  import { wf } from '../lib/api/wayfold';
  import { ApiError, reason } from '../lib/api/client';
  import type { Member, Mode, Pace, Place, Tag, Trip } from '../lib/api/types';
  import { tripContext } from '../lib/stores/trip.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { draft } from '../lib/planner/draft.svelte';
  import { clock, parseClock } from '../lib/format';
  import { memberBg, memberShape } from '../lib/visual';
  import InterestGrid, { type RowStatus } from '../lib/components/InterestGrid.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Button from '../lib/components/Button.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';

  const tripId = $derived(pathTripId(router.path));
  const trip = $derived(tripContext.trip && tripContext.trip.id === tripId ? tripContext.trip : null);

  // local editable copies of members (inputs keep text while typing)
  type Edit = { name: string; start: string; walk: string; errStart: string | null; errWalk: string | null; errName: string | null };
  let edits = $state<Record<number, Edit>>({});
  $effect(() => {
    if (!trip) return;
    const members = trip.members;
    untrack(() => {
      const next: Record<number, Edit> = {};
      for (const m of members) next[m.id] = edits[m.id] ?? fresh(m);
      edits = next;
    });
  });
  function fresh(m: Member): Edit {
    return { name: m.name, start: clock(m.earliest_start_min), walk: String(m.max_walk_m / 1000), errStart: null, errWalk: null, errName: null };
  }
  function replaceMember(m: Member) {
    if (!trip) return;
    tripContext.set({ ...trip, members: trip.members.map((x) => (x.id === m.id ? m : x)) });
  }
  async function refresh() {
    await tripContext.load();
    draft.invalidate();
  }

  async function patchMember(m: Member, body: Parameters<typeof wf.updateMember>[2]) {
    if (!trip) return false;
    try {
      const r = await wf.updateMember(trip.id, m.id, body);
      replaceMember(r);
      void refresh();
      return true;
    } catch (e) {
      toasts.error(`${m.name} not saved. ${reason(e)}`);
      return false;
    }
  }
  function saveName(m: Member) {
    const e = edits[m.id]!;
    e.errName = e.name.trim() ? null : 'Enter a name.';
    if (!e.errName && e.name.trim() !== m.name) void patchMember(m, { name: e.name.trim() });
  }
  function saveStart(m: Member) {
    const e = edits[m.id]!;
    const v = parseClock(e.start);
    e.errStart = v == null ? 'Enter a time like 08:30' : null;
    if (v != null && v !== m.earliest_start_min) void patchMember(m, { earliest_start_min: v });
  }
  function saveWalk(m: Member) {
    const e = edits[m.id]!;
    const v = Number(e.walk);
    const ok = Number.isFinite(v) && v >= 1 && v <= 30;
    e.errWalk = ok ? null : 'Walking limit is 1 to 30 km';
    if (ok && Math.round(v * 1000) !== m.max_walk_m) void patchMember(m, { max_walk_m: Math.round(v * 1000) });
  }

  // interest grid: optimistic, debounced 400 ms per member, merged patch
  let rowStatus = $state<Partial<Record<Tag, RowStatus>>>({});
  const pendingInterests = new Map<number, Partial<Record<Tag, number>>>();
  const timers = new Map<number, ReturnType<typeof setTimeout>>();
  function onInterest(memberId: number, tag: Tag, value: number) {
    if (!trip) return;
    const m = trip.members.find((x) => x.id === memberId);
    if (!m) return;
    replaceMember({ ...m, interests: { ...m.interests, [tag]: value } });
    const p = pendingInterests.get(memberId) ?? {};
    p[tag] = value;
    pendingInterests.set(memberId, p);
    rowStatus = { ...rowStatus, [tag]: 'saving' };
    clearTimeout(timers.get(memberId));
    timers.set(memberId, setTimeout(() => void flush(memberId), 400));
  }
  async function flush(memberId: number) {
    const p = pendingInterests.get(memberId);
    if (!p || !trip) return;
    pendingInterests.delete(memberId);
    const tags = Object.keys(p) as Tag[];
    try {
      const r = await wf.updateMember(trip.id, memberId, { interests: p });
      replaceMember(r);
      rowStatus = { ...rowStatus, ...Object.fromEntries(tags.map((t) => [t, 'saved'])) };
      void refresh();
    } catch {
      const again = { ...p, ...(pendingInterests.get(memberId) ?? {}) };
      failedInterests.set(memberId, again);
      rowStatus = { ...rowStatus, ...Object.fromEntries(tags.map((t) => [t, 'failed'])) };
    }
  }
  const failedInterests = new Map<number, Partial<Record<Tag, number>>>();
  function retryRow() {
    for (const [id, p] of failedInterests) {
      pendingInterests.set(id, { ...p, ...(pendingInterests.get(id) ?? {}) });
      failedInterests.delete(id);
      void flush(id);
    }
  }

  // add / remove
  let adding = $state(false);
  async function addMember() {
    if (!trip) return;
    adding = true;
    try {
      const used = new Set(trip.members.map((m) => m.color_index));
      const color = [1, 2, 3, 4, 5, 6].find((c) => !used.has(c)) ?? 1;
      await wf.addMember(trip.id, { name: `Traveler ${trip.members.length + 1}`, color_index: color });
      await refresh();
      toasts.success('Traveler added');
    } catch (e) {
      toasts.error(e instanceof ApiError && e.status === 409 ? 'A party has at most 6 travelers.' : `Traveler not added. ${reason(e)}`);
    } finally {
      adding = false;
    }
  }
  let removing = $state<Member | null>(null);
  let busy = $state(false);
  async function doRemove() {
    const m = removing;
    if (!m || !trip) return;
    busy = true;
    try {
      await wf.deleteMember(trip.id, m.id);
      removing = null;
      await refresh();
      toasts.success(`Removed ${m.name}.`);
    } catch (e) {
      toasts.error(`${m.name} not removed. ${reason(e)}`);
    } finally {
      busy = false;
    }
  }

  // settings
  let stays = $state<Place[]>([]);
  $effect(() => {
    void wf.places({ kind: ['stay'], limit: 500 }).then((r) => (stays = r.items)).catch(() => (stays = []));
  });
  type Settings = { title: string; start: string; days: string; budget: string; pace: Pace; mode: Mode; stay: string };
  let s = $state<Settings | null>(null);
  let sErr = $state<Record<string, string | null>>({});
  let savingSettings = $state(false);
  let needsCheck = $state(false);
  function load(t: Trip): Settings {
    return { title: t.title, start: t.start_date, days: String(t.days), budget: String(t.daily_budget_cents / 100), pace: t.pace, mode: t.mode, stay: t.stay_place_id == null ? '' : String(t.stay_place_id) };
  }
  const stayOptions = $derived.by(() => {
    const opts = [{ value: '', label: 'No stay' }, ...stays.map((p) => ({ value: String(p.id), label: p.name }))];
    if (trip?.stay_place_id != null && !stays.some((p) => p.id === trip.stay_place_id))
      opts.push({ value: String(trip.stay_place_id), label: trip.stay_name ?? `Place ${trip.stay_place_id}` });
    return opts;
  });
  let loadedFor = 0;
  $effect(() => {
    if (trip && loadedFor !== trip.id) {
      loadedFor = trip.id;
      s = load(trip);
    }
  });
  async function saveSettings(e: SubmitEvent) {
    e.preventDefault();
    if (!trip || !s) return;
    const days = Number(s.days);
    const budget = Math.round(Number(s.budget) * 100);
    sErr = {
      title: s.title.trim() ? null : 'Enter a title.',
      days: Number.isInteger(days) && days >= 1 && days <= 7 ? null : 'Days must be 1 to 7.',
      budget: Number.isFinite(budget) && budget >= 0 ? null : 'Enter a daily budget in dollars.',
    };
    if (Object.values(sErr).some(Boolean)) return;
    savingSettings = true;
    try {
      const t = await wf.updateTrip(trip.id, {
        title: s.title.trim(), start_date: s.start, days, daily_budget_cents: budget, pace: s.pace, mode: s.mode,
        stay_place_id: s.stay ? Number(s.stay) : null,
      });
      tripContext.set(t);
      s = load(t);
      if (draft.tripId === t.id) {
        draft.resize(t.days);
        draft.invalidate();
      }
      needsCheck = true;
      toasts.success('Settings saved');
    } catch (err) {
      if (err instanceof ApiError && err.status === 422) sErr = { ...sErr, stay: err.fieldErrors('stay_place_id')[0] ?? null };
      toasts.error(`Settings not saved. ${reason(err)}`);
    } finally {
      savingSettings = false;
    }
  }
</script>

<div class="mx-auto grid w-full max-w-7xl gap-6 px-6 py-8 lg:grid-cols-[1fr_22rem]">
  <div class="flex min-w-0 flex-col gap-4">
    <div class="flex items-center gap-4">
      <h1 class="text-2xl">Party</h1>
      {#if trip}<span class="text-ink-2">{trip.title}</span>{/if}
      <span class="flex-1"></span>
      {#if trip && trip.members.length > 0}
        <Button onclick={addMember} loading={adding} disabled={trip.members.length >= 6}>Add member</Button>
      {/if}
    </div>

    {#if tripContext.error && !trip}
      <ErrorState title="The party could not be loaded" message="Try again." onretry={() => tripContext.load()} />
    {:else if !trip}
      <div class="grid gap-3" aria-busy="true" aria-label="Loading party">
        <Skeleton height={90} /><Skeleton height={90} /><Skeleton height={240} />
      </div>
    {:else if trip.members.length === 0}
      <EmptyState title="Add the first traveler" message="Each person gets their own interests, earliest start and walking limit.">
        {#snippet action()}<Button variant="primary" onclick={addMember} loading={adding}>Add member</Button>{/snippet}
      </EmptyState>
    {:else}
      <div class="grid gap-3 md:grid-cols-2">
        {#each trip.members as m (m.id)}
          {@const e = edits[m.id]}
          {#if e}
            <fieldset class="u-card grid gap-3 p-4">
              <legend class="flex items-center gap-2 px-1 font-semibold">
                <span class="grid h-6 w-6 place-items-center text-2xs font-bold text-ink-inverse {memberBg(m.color_index)} {memberShape(m.color_index)}" aria-hidden="true">{m.name.slice(0, 1)}</span>{m.name}
              </legend>
              <Input label="Name" bind:value={e.name} error={e.errName} onblur={() => saveName(m)} />
              <div role="radiogroup" aria-label="{m.name} colour" class="flex gap-1.5">
                {#each [1, 2, 3, 4, 5, 6] as c (c)}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={m.color_index === c}
                    aria-label="Colour {c}"
                    class="h-6 w-6 {memberBg(c)} {memberShape(c)} {m.color_index === c ? 'outline-2 outline-offset-2 outline-ink' : ''}"
                    onclick={() => m.color_index !== c && patchMember(m, { color_index: c })}
                  ></button>
                {/each}
              </div>
              <div class="grid grid-cols-2 gap-3">
                <Input label="Earliest start" numeric bind:value={e.start} error={e.errStart} helper="HH:MM" onblur={() => saveStart(m)} />
                <Input label="Max walking" unit="km" numeric inputmode="decimal" bind:value={e.walk} error={e.errWalk} helper="1 to 30 km" onblur={() => saveWalk(m)} />
              </div>
              <div><Button size="sm" variant="danger" onclick={() => (removing = m)}>Remove {m.name}</Button></div>
            </fieldset>
          {/if}
        {/each}
      </div>
      <h2 class="text-lg">Interests</h2>
      <p class="-mt-3 text-xs text-ink-2">Arrow keys move, 0 to 3 set a weight, + or Space cycles. Changes save automatically.</p>
      <InterestGrid members={trip.members} onchange={onInterest} status={rowStatus} onretry={retryRow} />
    {/if}
  </div>

  <aside class="u-card h-fit p-4" aria-labelledby="settings-h">
    <h2 id="settings-h" class="mb-3 text-lg">Trip settings</h2>
    {#if s && trip}
      <form class="grid gap-3" onsubmit={saveSettings} novalidate>
        <Input label="Title" bind:value={s.title} error={sErr.title} />
        <div class="grid grid-cols-2 gap-3">
          <Input label="Start date" type="date" bind:value={s.start} />
          <Input label="Days" numeric inputmode="numeric" bind:value={s.days} error={sErr.days} helper="1 to 7" />
        </div>
        <Input label="Daily budget" unit="$" numeric inputmode="decimal" bind:value={s.budget} error={sErr.budget} helper="Per traveler" />
        <Segmented label="Pace" options={[{ value: 'relaxed', label: 'Relaxed' }, { value: 'balanced', label: 'Balanced' }, { value: 'packed', label: 'Packed' }]} bind:value={s.pace} />
        <Segmented label="Mode" options={[{ value: 'walk', label: 'Walk' }, { value: 'transit', label: 'Transit' }]} bind:value={s.mode} />
        <Select label="Stay" options={stayOptions} bind:value={s.stay} />
        {#if sErr.stay}<p class="text-xs text-danger-ink">{sErr.stay}</p>{/if}
        <div class="flex items-center gap-3">
          <Button variant="primary" type="submit" loading={savingSettings}>Save settings</Button>
          {#if needsCheck}<span class="text-xs text-warn-ink">Plan needs re-checking</span>{/if}
        </div>
      </form>
    {:else}
      <div class="grid gap-3" aria-busy="true" aria-label="Loading settings"><Skeleton height={32} /><Skeleton height={32} /><Skeleton height={32} /></div>
    {/if}
  </aside>
</div>

<ConfirmDialog
  open={removing != null}
  title="Remove {removing?.name ?? ''}?"
  message="Their interests are deleted and satisfaction is recalculated."
  confirmLabel="Remove"
  danger
  {busy}
  onconfirm={doRemove}
  oncancel={() => (removing = null)}
/>
