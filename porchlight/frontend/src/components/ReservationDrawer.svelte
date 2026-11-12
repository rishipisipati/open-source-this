<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { store, ApiError } from '../lib/store.svelte';
  import { ui } from '../lib/ui.svelte';
  import { toDay, fromDay, longDate, money } from '../lib/dates';
  import { CHANNELS, type Channel, type Reservation } from '../lib/types';
  import { removeWithUndo } from '../lib/actions';
  import Icon from '../lib/Icon.svelte';

  const d = ui.drawer!;
  const existing = d.mode === 'edit' && d.id ? store.reservationById.get(d.id) : undefined;
  const base: Partial<Reservation> = existing ?? d.prefill ?? {};

  function firstFree() {
    const a = base.start_date ? toDay(base.start_date) : store.today;
    const b = base.end_date ? toDay(base.end_date) : a + 2;
    return (store.properties.find((p) => !store.conflictFor(p.id, a, b)) ?? store.properties[0])?.id ?? '';
  }
  let property_id = $state(base.property_id ?? firstFree());
  let guest_name = $state(base.guest_name ?? '');
  let channel = $state<Channel>(base.channel ?? 'direct');
  let start_date = $state(base.start_date ?? fromDay(store.today));
  let end_date = $state(base.end_date ?? fromDay(store.today + 2));
  let guests = $state(base.guests && base.guests > 0 ? base.guests : 2);
  let notes = $state(base.notes ?? '');
  let totalTouched = $state(!!existing);
  let totalInput = $state(existing ? String(existing.total) : '');
  let saving = $state(false);
  let submitted = $state(false);
  let serverError = $state<{ field?: string; error: string } | null>(null);
  let nameEl: HTMLInputElement | undefined = $state();

  const prop = $derived(store.propertyById.get(property_id));
  const s = $derived(start_date ? toDay(start_date) : NaN);
  const e = $derived(end_date ? toDay(end_date) : NaN);
  const nights = $derived(Number.isFinite(s) && Number.isFinite(e) ? e - s : 0);
  const autoTotal = $derived(channel === 'block' ? 0 : (prop?.nightly_rate ?? 0) * Math.max(0, nights));
  const total = $derived(totalTouched ? Number(totalInput || 0) : autoTotal);
  const conflict = $derived(nights > 0 ? store.conflictFor(property_id, s, e, existing?.id) : undefined);

  const errors = $derived.by(() => {
    const out: Record<string, string> = {};
    if (channel !== 'block' && !guest_name.trim()) out.guest_name = "Add the guest's name";
    if (!start_date) out.start_date = 'Pick a check-in date';
    if (!end_date) out.end_date = 'Pick a check-out date';
    else if (nights < 1) out.end_date = 'Check-out must be at least one night after check-in';
    if (channel !== 'block' && prop && (guests < 1 || guests > prop.max_guests))
      out.guests = `${prop.name} sleeps 1–${prop.max_guests}`;
    if (totalTouched && (!/^\d+$/.test(totalInput.trim()) || Number(totalInput) < 0))
      out.total = 'Enter a whole-dollar amount, e.g. 540';
    if (serverError?.field && !out[serverError.field]) out[serverError.field] = serverError.error;
    return out;
  });
  const show = (f: string) => (submitted || f === 'end_date' || f === 'total' || serverError?.field === f) && errors[f];

  /** Next window with the same length that fits on this listing. */
  const nextFree = $derived.by(() => {
    if (!conflict || nights < 1) return null;
    for (let start = s + 1; start < s + 180; start++) {
      if (!store.conflictFor(property_id, start, start + nights, existing?.id)) return start;
    }
    return null;
  });
  const freeElsewhere = $derived(
    conflict && nights > 0
      ? store.properties.filter(
          (p) => p.id !== property_id && !store.conflictFor(p.id, s, e, existing?.id) && (channel === 'block' || guests <= p.max_guests),
        )
      : [],
  );

  async function submit() {
    submitted = true;
    serverError = null;
    if (Object.keys(errors).length || conflict) return;
    saving = true;
    const body: Partial<Reservation> = {
      property_id,
      guest_name: channel === 'block' ? '' : guest_name.trim(),
      channel,
      start_date,
      end_date,
      guests: channel === 'block' ? 0 : guests,
      total,
      notes,
    };
    try {
      if (existing) {
        await store.update(existing.id, body);
        store.toast('ok', `Saved ${body.guest_name || 'owner block'}`);
      } else {
        const r = await store.create(body);
        ui.selected = r.id;
        store.toast('ok', `Booked ${body.guest_name || 'owner block'} · ${nights} nights`);
      }
      ui.close();
    } catch (err) {
      serverError = err instanceof ApiError ? err.body : { error: 'Could not save' };
    } finally {
      saving = false;
    }
  }

  function onKey(ev: KeyboardEvent) {
    if (ev.key === 'Escape') {
      ev.preventDefault();
      ui.close();
    } else if (ev.key === 'Enter' && (ev.metaKey || ev.ctrlKey)) {
      ev.preventDefault();
      submit();
    }
  }

  onMount(async () => {
    await tick();
    if (!existing) nameEl?.focus();
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="fixed inset-0 z-40 bg-ink/25 backdrop-blur-[2px]" role="presentation" onclick={() => ui.close()}></div>
<div
  class="fixed inset-y-0 right-0 z-50 flex w-full max-w-[440px] flex-col border-l border-line-strong bg-paper shadow-[-24px_0_60px_-20px_rgba(31,27,22,0.35)]"
  role="dialog"
  aria-modal="true"
  aria-labelledby="drawer-title"
>
  <header class="flex items-start justify-between border-b border-line px-6 pt-5 pb-4">
    <div>
      <p class="eyebrow">{existing ? 'Edit stay' : 'New stay'}</p>
      <h2 id="drawer-title" class="font-display text-[24px] leading-tight font-[560]">
        {channel === 'block' ? 'Owner block' : guest_name.trim() || 'Untitled guest'}
      </h2>
      {#if nights > 0}
        <p class="mt-0.5 text-[13px] text-muted">{longDate(s)} → {longDate(e)} · {nights} night{nights === 1 ? '' : 's'}</p>
      {/if}
    </div>
    <button class="rounded-lg p-1.5 text-muted hover:bg-sunk hover:text-ink" onclick={() => ui.close()} aria-label="Close">
      <Icon name="x" size={18} />
    </button>
  </header>

  <form
    class="scroll-thin flex-1 space-y-5 overflow-y-auto px-6 py-5"
    novalidate
    onsubmit={(ev) => {
      ev.preventDefault();
      submit();
    }}
  >
    <fieldset>
      <legend class="field-label">Channel</legend>
      <div class="grid grid-cols-5 gap-1 rounded-xl border border-line-strong bg-panel p-1">
        {#each CHANNELS as c (c.id)}
          <button
            type="button"
            class="rounded-lg px-1 py-1.5 text-[11.5px] font-semibold transition {channel === c.id ? 'text-white shadow' : 'text-ink-2 hover:bg-sunk'}"
            style={channel === c.id ? `background:var(--color-ch-${c.id})` : ''}
            aria-pressed={channel === c.id}
            onclick={() => (channel = c.id)}
          >{c.id === 'block' ? 'Block' : c.id === 'booking' ? 'Booking' : c.label}</button>
        {/each}
      </div>
    </fieldset>

    <div>
      <label class="field-label" for="f-prop">Listing</label>
      <select id="f-prop" class="field" bind:value={property_id}>
        {#each store.properties as p (p.id)}
          <option value={p.id}>{p.name} — {p.city}</option>
        {/each}
      </select>
    </div>

    {#if channel !== 'block'}
      <div>
        <label class="field-label" for="f-name">Guest name</label>
        <input
          id="f-name"
          class="field"
          bind:this={nameEl}
          bind:value={guest_name}
          placeholder="e.g. Maya Thompson"
          autocomplete="off"
          aria-invalid={!!show('guest_name')}
          aria-describedby="e-name"
        />
        {#if show('guest_name')}<p id="e-name" class="field-error"><Icon name="alert" size={13} />{errors.guest_name}</p>{/if}
      </div>
    {/if}

    <div class="grid grid-cols-2 gap-3">
      <div>
        <label class="field-label" for="f-in">Check-in</label>
        <input id="f-in" type="date" class="field font-mono text-[13px]" bind:value={start_date} aria-invalid={!!show('start_date')} />
        <p class="mt-1 text-[11.5px] text-muted">from {prop?.checkin_time ?? '16:00'}</p>
        {#if show('start_date')}<p class="field-error">{errors.start_date}</p>{/if}
      </div>
      <div>
        <label class="field-label" for="f-out">Check-out</label>
        <input id="f-out" type="date" class="field font-mono text-[13px]" bind:value={end_date} aria-invalid={!!show('end_date')} aria-describedby="e-out" />
        <p class="mt-1 text-[11.5px] text-muted">by {prop?.checkout_time ?? '10:00'}</p>
        {#if show('end_date')}<p id="e-out" class="field-error"><Icon name="alert" size={13} />{errors.end_date}</p>{/if}
      </div>
    </div>

    {#if conflict}
      <div class="rounded-xl border border-danger/40 bg-danger/8 p-3 text-[13px]" role="alert">
        <p class="flex items-center gap-1.5 font-semibold text-danger">
          <Icon name="alert" size={15} /> Overlaps {conflict.guest_name || 'an owner block'}
        </p>
        <p class="mt-0.5 text-ink-2">
          {prop?.short} is taken {longDate(toDay(conflict.start_date))} → {longDate(toDay(conflict.end_date))}.
        </p>
        <div class="mt-2 flex flex-wrap gap-1.5">
          {#if nextFree !== null}
            <button
              type="button"
              class="btn py-1 text-[12px]"
              onclick={() => {
                start_date = fromDay(nextFree!);
                end_date = fromDay(nextFree! + nights);
              }}>Next open: {longDate(nextFree)}</button
            >
          {/if}
          {#each freeElsewhere.slice(0, 3) as p (p.id)}
            <button type="button" class="btn py-1 text-[12px]" onclick={() => (property_id = p.id)}>
              <span class="h-2 w-2 rounded-full" style="background:{p.color}"></span>{p.short} is free
            </button>
          {/each}
        </div>
      </div>
    {/if}

    {#if channel !== 'block'}
      <div class="grid grid-cols-2 gap-3">
        <div>
          <span class="field-label" id="l-guests">Guests</span>
          <div class="flex items-center rounded-lg border border-line-strong bg-white {show('guests') ? 'border-danger' : ''}" role="group" aria-labelledby="l-guests">
            <button type="button" class="px-3 py-2 text-ink-2 hover:text-ink disabled:opacity-30" aria-label="Fewer guests" disabled={guests <= 1} onclick={() => guests--}>−</button>
            <input class="w-full bg-transparent text-center font-mono text-[14px] outline-none" type="number" min="1" max={prop?.max_guests} bind:value={guests} aria-label="Guests" />
            <button type="button" class="px-3 py-2 text-ink-2 hover:text-ink disabled:opacity-30" aria-label="More guests" disabled={!!prop && guests >= prop.max_guests} onclick={() => guests++}>+</button>
          </div>
          <p class="mt-1 text-[11.5px] {show('guests') ? 'font-medium text-danger' : 'text-muted'}">{show('guests') || `sleeps up to ${prop?.max_guests ?? '–'}`}</p>
        </div>
        <div>
          <label class="field-label" for="f-total">Total (USD)</label>
          <div class="relative">
            <span class="absolute top-1/2 left-3 -translate-y-1/2 text-muted">$</span>
            <input
              id="f-total"
              class="field pl-6 font-mono text-[13px]"
              inputmode="numeric"
              value={totalTouched ? totalInput : String(autoTotal)}
              oninput={(ev) => {
                totalTouched = true;
                totalInput = (ev.target as HTMLInputElement).value;
              }}
              aria-invalid={!!show('total')}
            />
          </div>
          {#if show('total')}
            <p class="field-error">{errors.total}</p>
          {:else if totalTouched}
            <button type="button" class="mt-1 text-[11.5px] font-medium text-ember underline-offset-2 hover:underline" onclick={() => (totalTouched = false)}>
              Reset to {money(autoTotal)}
            </button>
          {:else}
            <p class="mt-1 text-[11.5px] text-muted">{nights} × {money(prop?.nightly_rate ?? 0)} (auto)</p>
          {/if}
        </div>
      </div>
    {/if}

    <div>
      <label class="field-label" for="f-notes">Notes <span class="font-normal tracking-normal text-muted normal-case">— internal only</span></label>
      <textarea id="f-notes" class="field min-h-20 resize-y" bind:value={notes} placeholder={channel === 'block' ? 'e.g. Owner stay, deep clean, repairs' : 'e.g. Arriving late, celebrating anniversary'}></textarea>
    </div>

    {#if serverError && !serverError.field}
      <p class="field-error rounded-lg bg-danger/8 p-2" role="alert"><Icon name="alert" size={14} />{serverError.error}</p>
    {/if}
    <button type="submit" class="hidden">Save</button>
  </form>

  <footer class="flex items-center gap-2 border-t border-line bg-panel px-6 py-4">
    {#if existing}
      <button class="btn text-danger hover:border-danger/50" onclick={() => { ui.close(); removeWithUndo(existing); }}>
        <Icon name="trash" size={15} /> Delete
      </button>
      {#if existing.channel !== 'block'}
        <button class="btn" onclick={() => { ui.close(); store.openThread(existing.id); }}>
          <Icon name="chat" size={15} /> Message
        </button>
      {/if}
    {/if}
    <div class="ml-auto flex items-center gap-2">
      {#if channel !== 'block' && nights > 0}<span class="font-display text-[18px] font-[560] tabular-nums">{money(total)}</span>{/if}
      <button class="btn-primary" disabled={saving} onclick={submit}>
        {saving ? 'Saving…' : existing ? 'Save' : 'Book stay'}
        <span class="rounded bg-white/15 px-1 font-mono text-[10.5px]">⌘↵</span>
      </button>
    </div>
  </footer>
</div>
