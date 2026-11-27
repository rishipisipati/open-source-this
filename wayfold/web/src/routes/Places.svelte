<script lang="ts">
  import { untrack } from 'svelte';
  import { wf, type PlaceQuery } from '../lib/api/wayfold';
  import { ApiError, reason } from '../lib/api/client';
  import type { Place, PlaceInput, PlaceKind, Tag } from '../lib/api/types';
  import { KINDS, TAGS } from '../lib/api/types';
  import { catalog } from '../lib/stores/trip.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { clock, decimal, dollars, mins, parseClock, relative } from '../lib/format';
  import { kindLabel } from '../lib/visual';
  import { isTyping } from '../lib/components/rowNav';
  import type { Column, Sort } from '../lib/components/table';
  import Table from '../lib/components/Table.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Button from '../lib/components/Button.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Kbd from '../lib/components/Kbd.svelte';

  $effect(() => {
    void catalog.loadMap();
  });

  // ---- list (server-side filters, client-side sort)
  let q = $state('');
  let kind = $state('');
  let district = $state('');
  let rows = $state<Place[]>([]);
  let loaded = $state(false);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let sort = $state<Sort>({ key: 'name', dir: 'ascending' });
  let seq = 0;
  const query = $derived<PlaceQuery>({ q: q.trim() || undefined, kind: kind ? [kind as PlaceKind] : undefined, district_id: district ? Number(district) : undefined, limit: 500 });
  const filtered = $derived(Boolean(query.q || query.kind || query.district_id));
  let t: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const qq = $state.snapshot(query) as PlaceQuery;
    clearTimeout(t);
    t = setTimeout(() => void load(qq), untrack(() => loaded) ? 200 : 0);
  });
  async function load(qq: PlaceQuery = query) {
    const my = ++seq;
    loading = true;
    error = null;
    try {
      const r = await wf.places(qq);
      if (my === seq) {
        rows = r.items;
        loaded = true;
      }
    } catch (e) {
      if (my === seq) error = reason(e);
    } finally {
      if (my === seq) loading = false;
    }
  }
  function clearFilters() {
    q = '';
    kind = '';
    district = '';
  }
  const columns: Column<Place>[] = [
    { key: 'name', label: 'Name', sortable: true },
    { key: 'kind', label: 'Kind', sortable: true },
    { key: 'district_name', label: 'District', sortable: true },
    { key: 'price_level', label: 'Price', sortable: true, align: 'right' },
    { key: 'rating_tenths', label: 'Rating', sortable: true, align: 'right' },
    { key: 'duration_min', label: 'Duration', sortable: true, align: 'right' },
    { key: 'tags', label: 'Tags', value: (p) => p.tags.join(' ') },
    { key: 'updated_at', label: 'Updated', sortable: true },
  ];
  const districts = $derived((catalog.map?.districts ?? []).map((d) => ({ value: String(d.id), label: d.name })));

  // ---- drawer form (strings while editing)
  type Range = { open: string; close: string };
  type Form = {
    name: string; kind: PlaceKind; district: string; lat: string; lon: string; price: string; cost: string;
    duration: string; rating: string; tags: Tag[]; hours: Range[][];
  };
  let editing = $state<Place | 'new' | null>(null);
  let form = $state<Form | null>(null);
  let initial = '';
  let errs = $state<Record<string, string | null>>({});
  let saving = $state(false);
  let confirmDiscard = $state(false);
  let confirmDelete = $state(false);
  let deleting = $state(false);
  const DAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

  function toForm(p: Place | null): Form {
    if (!p)
      return {
        name: '', kind: 'sight', district: districts[0]?.value ?? '1', lat: '40.15', lon: '-70.03', price: '1', cost: '0',
        duration: '60', rating: '4.0', tags: [], hours: DAYS.map(() => [{ open: '09:00', close: '18:00' }]),
      };
    return {
      name: p.name, kind: p.kind, district: String(p.district_id), lat: String(p.lat), lon: String(p.lon), price: String(p.price_level),
      cost: String(p.typical_cost_cents / 100), duration: String(p.duration_min), rating: decimal(p.rating_tenths / 10, 1), tags: [...p.tags],
      hours: DAYS.map((_, i) => (p.hours[i] ?? []).map((r) => ({ open: clock(r.open_min), close: clock(r.close_min) }))),
    };
  }
  function open(p: Place | 'new') {
    editing = p;
    form = toForm(p === 'new' ? null : p);
    initial = JSON.stringify(form);
    errs = {};
  }
  const dirty = $derived(form != null && JSON.stringify(form) !== initial);
  function requestClose() {
    if (dirty) confirmDiscard = true;
    else editing = null;
  }
  function toggleTag(t: Tag) {
    if (!form) return;
    if (form.tags.includes(t)) form.tags = form.tags.filter((x) => x !== t);
    else if (form.tags.length >= 5) errs = { ...errs, tags: 'Pick up to 5 tags' };
    else {
      form.tags = [...form.tags, t];
      errs = { ...errs, tags: null };
    }
  }
  function copyToAll(i: number) {
    if (!form) return;
    const src = form.hours[i] ?? [];
    form.hours = form.hours.map(() => src.map((r) => ({ ...r })));
  }

  function validate(f: Form): PlaceInput | null {
    const e: Record<string, string | null> = {};
    const lat = Number(f.lat);
    const lon = Number(f.lon);
    const rating = Math.round(Number(f.rating) * 10);
    const duration = Number(f.duration);
    const cost = Math.round(Number(f.cost) * 100);
    if (!f.name.trim()) e.name = 'Enter a name.';
    if (!Number.isFinite(lat) || f.lat.trim() === '') e.lat = 'Enter a latitude.';
    if (!Number.isFinite(lon) || f.lon.trim() === '') e.lon = 'Enter a longitude.';
    if (!Number.isFinite(rating) || rating < 0 || rating > 50) e.rating = 'Rating is 0.0 to 5.0.';
    if (!Number.isInteger(duration) || duration < 1) e.duration = 'Enter minutes, like 60.';
    if (!Number.isFinite(cost) || cost < 0) e.cost = 'Enter a cost in dollars.';
    if (f.tags.length > 5) e.tags = 'Pick up to 5 tags';
    const hours = f.hours.map((day, di) =>
      day.map((r, ri) => {
        const o = parseClock(r.open);
        const c = parseClock(r.close, 1800);
        if (o == null || c == null) e[`h${di}-${ri}`] = 'Use HH:MM.';
        else if (c <= o) e[`h${di}-${ri}`] = 'Close after open.';
        return { open_min: o ?? 0, close_min: c ?? 0 };
      }),
    );
    errs = e;
    if (Object.values(e).some(Boolean)) return null;
    return {
      name: f.name.trim(), kind: f.kind, district_id: Number(f.district), lat, lon, tags: f.tags, price_level: Number(f.price),
      typical_cost_cents: cost, duration_min: duration, rating_tenths: rating, hours,
    };
  }
  async function save(e?: Event) {
    e?.preventDefault();
    if (!form || !editing || saving) return;
    const body = validate(form);
    if (!body) return;
    saving = true;
    try {
      const p = editing === 'new' ? await wf.createPlace(body) : await wf.updatePlace(editing.id, body);
      rows = editing === 'new' ? [...rows, p] : rows.map((x) => (x.id === p.id ? p : x));
      catalog.upsert(p);
      editing = null;
      toasts.success('Place saved');
    } catch (err) {
      if (err instanceof ApiError && (err.status === 422 || err.status === 409)) {
        const f = (k: string) => err.fieldErrors(k)[0] ?? null;
        errs = { ...errs, name: err.status === 409 ? err.message : f('name'), lat: f('lat'), lon: f('lon'), tags: f('tags') };
      }
      toasts.error(`Place not saved. ${reason(err)}`);
    } finally {
      saving = false;
    }
  }
  async function doDelete() {
    if (!editing || editing === 'new') return;
    const p = editing;
    deleting = true;
    try {
      await wf.deletePlace(p.id);
      rows = rows.filter((x) => x.id !== p.id);
      catalog.remove(p.id);
      confirmDelete = false;
      editing = null;
      toasts.success('Place deleted');
    } catch (err) {
      toasts.error(`Place not deleted. ${reason(err)}`);
    } finally {
      deleting = false;
    }
  }
  function onkeydown(e: KeyboardEvent) {
    if (editing && (e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void save();
      return;
    }
    if (e.key === 'n' && !editing && !e.metaKey && !e.ctrlKey && !e.altKey && !isTyping(e) && !document.querySelector('[aria-modal="true"]')) {
      e.preventDefault();
      open('new');
    }
  }
  const title = $derived(editing === 'new' ? 'New place' : (editing?.name ?? ''));
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-7xl flex-col gap-4 px-6 py-8">
  <div class="flex flex-wrap items-end gap-3">
    <h1 class="mr-4 text-2xl">Places</h1>
    <Input label="Search" hideLabel type="search" placeholder="Search places" bind:value={q} class="w-56" />
    <Select label="Kind" hideLabel options={[{ value: '', label: 'All kinds' }, ...KINDS.map((k) => ({ value: k, label: kindLabel[k] }))]} bind:value={kind} />
    <Select label="District" hideLabel options={[{ value: '', label: 'All districts' }, ...districts]} bind:value={district} />
    <span class="flex-1"></span>
    <Button variant="primary" onclick={() => open('new')} aria-keyshortcuts="N">New place <Kbd>N</Kbd></Button>
  </div>

  {#if error}
    <ErrorState title="Places could not be loaded" message="Try again." onretry={() => load()} />
  {:else if loaded && rows.length === 0 && !filtered}
    <EmptyState title="No places yet" message="Add the stays, sights and restaurants your travelers can choose from.">
      {#snippet action()}<Button variant="primary" onclick={() => open('new')}>New place</Button>{/snippet}
    </EmptyState>
  {:else if loaded && rows.length === 0}
    <EmptyState title="No places match" message="Remove a filter or search for another name.">
      {#snippet action()}<Button onclick={clearFilters}>Clear filters</Button>{/snippet}
    </EmptyState>
  {:else}
    <div class="u-card overflow-auto {loading && loaded ? 'opacity-70' : ''}" aria-busy={!loaded}>
      <Table caption="Places" {columns} {rows} key={(r) => r.id} bind:sort loading={!loaded} onrowclick={(r) => open(r)} selected={editing && editing !== 'new' ? editing.id : null}>
        {#snippet row(p)}
          <td class="font-medium">{p.name}</td>
          <td>{kindLabel[p.kind]}</td>
          <td>{p.district_name}</td>
          <td class="r num">{p.price_level === 0 ? 'Free' : '$'.repeat(p.price_level)}</td>
          <td class="r num">{decimal(p.rating_tenths / 10, 1)}</td>
          <td class="r num">{mins(p.duration_min)}</td>
          <td class="text-ink-2">{p.tags.join(', ')}</td>
          <td class="num text-ink-2">{relative(p.updated_at)}</td>
        {/snippet}
      </Table>
    </div>
  {/if}
</div>

<Drawer open={editing != null} {title} onclose={requestClose} width={448}>
  {#if form}
    <form id="place-form" class="grid gap-3" onsubmit={save} novalidate>
      <Input label="Name" bind:value={form.name} error={errs.name} />
      <div class="grid grid-cols-2 gap-3">
        <Select label="Kind" options={KINDS.map((k) => ({ value: k, label: kindLabel[k] }))} bind:value={form.kind} />
        <Select label="District" options={districts.length ? districts : [{ value: form.district, label: `District ${form.district}` }]} bind:value={form.district} />
      </div>
      <div class="grid grid-cols-2 gap-3">
        <Input label="Latitude" numeric bind:value={form.lat} error={errs.lat} helper="Port Calloway spans 40.10 to 40.19 N" />
        <Input label="Longitude" numeric bind:value={form.lon} error={errs.lon} />
      </div>
      <Segmented label="Price level" options={['0', '1', '2', '3', '4'].map((v) => ({ value: v, label: v === '0' ? 'Free' : '$'.repeat(Number(v)) }))} bind:value={form.price} />
      <div class="grid grid-cols-3 gap-3">
        <Input label="Typical cost" unit="$" numeric bind:value={form.cost} error={errs.cost} helper={form.cost ? dollars(Math.round(Number(form.cost) * 100) || 0) : undefined} />
        <Input label="Duration" unit="min" numeric bind:value={form.duration} error={errs.duration} />
        <Input label="Rating" numeric bind:value={form.rating} error={errs.rating} helper="0.0 to 5.0" />
      </div>
      <fieldset aria-describedby={errs.tags ? 'tags-err' : undefined}>
        <legend class="mb-1 text-xs font-semibold text-ink-2">Tags ({form.tags.length} of 5)</legend>
        <div class="flex flex-wrap gap-1">
          {#each TAGS as tg (tg)}
            <button type="button" aria-pressed={form.tags.includes(tg)} onclick={() => toggleTag(tg)} class="rounded-pill border px-2 text-xs {form.tags.includes(tg) ? 'border-accent bg-accent-soft font-semibold text-accent-ink' : 'border-line-strong text-ink-2'}">{tg}</button>
          {/each}
        </div>
        {#if errs.tags}<p id="tags-err" class="mt-1 text-xs text-danger-ink">{errs.tags}</p>{/if}
      </fieldset>
      <fieldset class="grid gap-1.5">
        <legend class="mb-1 text-xs font-semibold text-ink-2">Opening hours</legend>
        {#each form.hours as day, di (di)}
          <div class="grid grid-cols-[2.5rem_4.5rem_1fr] items-start gap-2" role="group" aria-label={DAYS[di]}>
            <span class="pt-1.5 font-medium">{DAYS[di]}</span>
            <label class="flex items-center gap-1 pt-1.5 text-xs">
              <input type="checkbox" checked={day.length === 0} onchange={(e) => (form!.hours[di] = (e.currentTarget as HTMLInputElement).checked ? [] : [{ open: '09:00', close: '18:00' }])} />closed
            </label>
            <div class="grid gap-1">
              {#each day as r, ri (ri)}
                <div class="flex items-center gap-1">
                  <Input label="{DAYS[di]} opens" hideLabel numeric bind:value={r.open} class="w-18" error={errs[`h${di}-${ri}`] ? ' ' : null} />
                  <span aria-hidden="true">–</span>
                  <Input label="{DAYS[di]} closes" hideLabel numeric bind:value={r.close} class="w-18" error={errs[`h${di}-${ri}`] ? ' ' : null} />
                  {#if ri === 1}<Button size="sm" variant="ghost" onclick={() => form!.hours[di]!.splice(1, 1)} aria-label="Remove second range for {DAYS[di]}">×</Button>{/if}
                </div>
                {#if errs[`h${di}-${ri}`]}<p class="text-xs text-danger-ink">{errs[`h${di}-${ri}`]}</p>{/if}
              {/each}
              <div class="flex gap-3 text-xs">
                {#if day.length === 1}<button type="button" class="text-accent-ink underline" onclick={() => form!.hours[di]!.push({ open: '18:00', close: '22:00' })}>Add range</button>{/if}
                {#if di === 0}<button type="button" class="text-accent-ink underline" onclick={() => copyToAll(0)}>Copy to all days</button>{/if}
              </div>
            </div>
          </div>
        {/each}
      </fieldset>
    </form>
  {/if}
  {#snippet footer()}
    {#if editing && editing !== 'new'}<Button variant="danger" onclick={() => (confirmDelete = true)}>Delete place</Button>{/if}
    <span class="flex-1"></span>
    <Button onclick={requestClose}>Cancel</Button>
    <Button variant="primary" type="submit" form="place-form" loading={saving}>Save place <Kbd>Ctrl S</Kbd></Button>
  {/snippet}
</Drawer>

<ConfirmDialog open={confirmDiscard} title="Discard changes?" cancelLabel="Keep editing" confirmLabel="Discard" danger onconfirm={() => { confirmDiscard = false; editing = null; }} oncancel={() => (confirmDiscard = false)} />
<ConfirmDialog
  open={confirmDelete}
  title="Delete '{editing && editing !== 'new' ? editing.name : ''}'?"
  message="It is removed from every trip that uses it. You cannot undo this."
  confirmLabel="Delete place"
  danger
  busy={deleting}
  onconfirm={doDelete}
  oncancel={() => (confirmDelete = false)}
/>
