<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { store } from '../lib/store.svelte';
  import { ui, typing } from '../lib/ui.svelte';
  import { toDay, longDate, shortDate, relativeTime, money } from '../lib/dates';
  import { channelLabel, type Reservation, type Template } from '../lib/types';
  import Icon from '../lib/Icon.svelte';

  type Filter = 'all' | 'unread' | 'arriving' | 'inhouse';
  let filter = $state<Filter>('all');
  let query = $state('');
  let draft = $state('');
  let asNote = $state(false);
  let sending = $state(false);
  let composeError = $state('');
  let pickerOpen = $state(false);
  let pickerIdx = $state(0);
  let composer: HTMLTextAreaElement | undefined = $state();
  let scroller: HTMLDivElement | undefined = $state();
  let searchEl: HTMLInputElement | undefined = $state();

  function stage(r: Reservation) {
    const t = store.today;
    const s = toDay(r.start_date);
    const e = toDay(r.end_date);
    if (t < s) {
      const n = s - t;
      return { key: 'upcoming', label: n === 1 ? 'Arrives tomorrow' : `Arrives in ${n}d`, soon: n <= 7 };
    }
    if (t < e) return { key: 'inhouse', label: t === s ? 'Arriving today' : 'In-house', soon: true };
    return { key: 'past', label: t === e ? 'Departing today' : 'Checked out', soon: false };
  }

  const items = $derived.by(() => {
    const byRes = new Map(store.threads.map((t) => [t.reservation_id, t]));
    const list: { r: Reservation; t?: (typeof store.threads)[number] }[] = [];
    for (const t of store.threads) {
      const r = store.reservationById.get(t.reservation_id);
      if (r) list.push({ r, t });
    }
    for (const r of store.reservations) {
      if (r.channel === 'block' || byRes.has(r.id)) continue;
      const s = toDay(r.start_date);
      if (s >= store.today && s <= store.today + 14) list.push({ r });
    }
    const q = query.trim().toLowerCase();
    return list.filter(({ r, t }) => {
      if (q && !r.guest_name.toLowerCase().includes(q) && !(t?.last_body.toLowerCase().includes(q))) return false;
      const st = stage(r);
      if (filter === 'unread') return (t?.unread ?? 0) > 0;
      if (filter === 'arriving') return st.key === 'upcoming' && st.soon;
      if (filter === 'inhouse') return st.key === 'inhouse';
      return true;
    });
  });

  const counts = $derived({
    unread: store.threads.filter((t) => t.unread > 0).length,
  });

  let wide = $state(true);
  const active = $derived(
    store.activeThread && store.reservationById.get(store.activeThread)
      ? store.activeThread
      : wide
        ? (items[0]?.r.id ?? null)
        : null,
  );
  const res = $derived(active ? store.reservationById.get(active) : undefined);
  const prop = $derived(res ? store.propertyById.get(res.property_id) : undefined);
  const msgs = $derived(active ? store.messages[active] : undefined);

  $effect(() => {
    const id = active;
    if (!id) return;
    store.loadMessages(id).then(async () => {
      await tick();
      scroller?.scrollTo({ top: scroller.scrollHeight });
    }).catch(() => {});
  });

  function vars(r: Reservation): Record<string, string> {
    const p = store.propertyById.get(r.property_id);
    const nights = toDay(r.end_date) - toDay(r.start_date);
    return {
      guest: r.guest_name,
      first_name: r.guest_name.split(' ')[0] ?? '',
      property: p?.name ?? '',
      checkin_date: longDate(toDay(r.start_date)),
      checkout_date: longDate(toDay(r.end_date)),
      checkin_time: p?.checkin_time ?? '',
      checkout_time: p?.checkout_time ?? '',
      nights: String(nights),
      wifi: p?.wifi ?? '',
    };
  }

  /** Split text into literal and variable parts for the live preview. */
  function parts(text: string, r: Reservation) {
    const v = vars(r);
    const out: { text: string; kind: 'lit' | 'var' | 'bad' }[] = [];
    let last = 0;
    for (const m of text.matchAll(/\{\{\s*(\w+)\s*\}\}/g)) {
      if (m.index! > last) out.push({ text: text.slice(last, m.index), kind: 'lit' });
      const val = v[m[1]];
      out.push(val !== undefined ? { text: val, kind: 'var' } : { text: m[0], kind: 'bad' });
      last = m.index! + m[0].length;
    }
    if (last < text.length) out.push({ text: text.slice(last), kind: 'lit' });
    return out;
  }
  const render = (text: string, r: Reservation) => parts(text, r).map((p) => p.text).join('');
  const preview = $derived(res && draft.includes('{{') ? parts(draft, res) : null);
  const badVars = $derived(preview?.filter((p) => p.kind === 'bad').map((p) => p.text) ?? []);

  async function send() {
    composeError = '';
    if (!res) return;
    if (!draft.trim()) {
      composeError = 'Write a message first';
      composer?.focus();
      return;
    }
    if (badVars.length) {
      composeError = `Unknown variable ${badVars[0]} — pick one from Templates or remove it`;
      return;
    }
    sending = true;
    try {
      await store.send(res.id, render(draft, res), asNote ? 'note' : 'out');
      draft = '';
      await tick();
      scroller?.scrollTo({ top: scroller.scrollHeight, behavior: 'smooth' });
    } catch (e) {
      composeError = e instanceof Error ? e.message : 'Could not send';
    } finally {
      sending = false;
    }
  }

  function insertTemplate(t: Template) {
    draft = draft.trim() ? `${draft.trimEnd()}\n\n${t.body}` : t.body;
    pickerOpen = false;
    tick().then(() => composer?.focus());
  }

  function select(id: string) {
    store.activeThread = id;
    composeError = '';
  }

  function onKey(e: KeyboardEvent) {
    if (store.view !== 'inbox' || ui.drawer || ui.help) return;
    if (pickerOpen) {
      if (e.key === 'ArrowDown') { e.preventDefault(); pickerIdx = (pickerIdx + 1) % store.templates.length; }
      else if (e.key === 'ArrowUp') { e.preventDefault(); pickerIdx = (pickerIdx - 1 + store.templates.length) % store.templates.length; }
      else if (e.key === 'Enter') { e.preventDefault(); insertTemplate(store.templates[pickerIdx]); }
      else if (e.key === 'Escape') { e.preventDefault(); pickerOpen = false; }
      return;
    }
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'j') {
      e.preventDefault();
      pickerOpen = true;
      pickerIdx = 0;
      return;
    }
    if (typing(e)) return;
    const i = items.findIndex((x) => x.r.id === active);
    if (e.key === 'j' || e.key === 'ArrowDown') {
      e.preventDefault();
      const n = items[Math.min(items.length - 1, i + 1)];
      if (n) select(n.r.id);
    } else if (e.key === 'k' || e.key === 'ArrowUp') {
      e.preventDefault();
      const n = items[Math.max(0, i - 1)];
      if (n) select(n.r.id);
    } else if (e.key === 'r') {
      e.preventDefault();
      composer?.focus();
    } else if (e.key === '/') {
      e.preventDefault();
      searchEl?.focus();
    }
  }

  onMount(() => {
    const mq = window.matchMedia('(min-width: 768px)');
    wide = mq.matches;
    mq.onchange = () => (wide = mq.matches);
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  function dayLabel(iso: string) {
    const d = new Date(iso);
    const today = new Date();
    if (d.toDateString() === today.toDateString()) return 'Today';
    const y = new Date(today.getTime() - 86400000);
    if (d.toDateString() === y.toDateString()) return 'Yesterday';
    return d.toLocaleDateString('en-US', { weekday: 'long', month: 'short', day: 'numeric' });
  }
  const time = (iso: string) => new Date(iso).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' });
</script>

<section class="grid h-full min-h-0 grid-cols-1 md:grid-cols-[320px_1fr] xl:grid-cols-[340px_1fr_300px]">
  <!-- Thread list -->
  <aside class="flex min-h-0 flex-col border-r border-line bg-panel {active ? 'hidden md:flex' : 'flex'}">
    <div class="px-5 pt-5 pb-3">
      <p class="eyebrow">Unified inbox</p>
      <h1 class="font-display text-[30px] leading-none font-[560] tracking-[-0.02em]">Guests</h1>
      <label class="relative mt-4 block">
        <span class="sr-only">Search conversations</span>
        <Icon name="search" size={15} class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-muted" />
        <input bind:this={searchEl} bind:value={query} class="w-full rounded-lg border border-line-strong bg-white py-1.5 pr-3 pl-8 text-[13px] outline-none focus:border-ember" placeholder="Search guests and messages" />
      </label>
      <div class="mt-3 flex gap-1" role="tablist">
        {#each [['all', 'All'], ['unread', `Unread${counts.unread ? ` ${counts.unread}` : ''}`], ['arriving', 'Arriving'], ['inhouse', 'In-house']] as [id, label] (id)}
          <button
            role="tab"
            aria-selected={filter === id}
            class="rounded-full px-2.5 py-1 text-[12px] font-semibold transition {filter === id ? 'bg-ink text-paper' : 'text-ink-2 hover:bg-sunk'}"
            onclick={() => (filter = id as Filter)}>{label}</button
          >
        {/each}
      </div>
    </div>
    <ul class="scroll-thin min-h-0 flex-1 overflow-y-auto border-t border-line">
      {#each items as { r, t } (r.id)}
        {@const st = stage(r)}
        {@const p = store.propertyById.get(r.property_id)}
        <li>
          <button
            class="relative flex w-full gap-3 border-b border-line/70 px-5 py-3 text-left transition {active === r.id ? 'bg-glow/15' : 'hover:bg-sunk/60'}"
            onclick={() => select(r.id)}
            aria-current={active === r.id}
          >
            {#if active === r.id}<span class="absolute inset-y-2 left-0 w-[3px] rounded-r bg-ember"></span>{/if}
            <span class="grid h-9 w-9 shrink-0 place-items-center rounded-full font-display text-[14px] font-[600] text-white" style="background:{p?.color}">
              {r.guest_name.split(' ').map((x) => x[0]).slice(0, 2).join('')}
            </span>
            <span class="min-w-0 flex-1">
              <span class="flex items-center gap-2">
                <span class="truncate text-[13.5px] {t?.unread ? 'font-bold' : 'font-semibold'}">{r.guest_name}</span>
                <span class="ml-auto shrink-0 text-[11px] text-muted">{t ? relativeTime(t.last_at) : ''}</span>
              </span>
              <span class="mt-0.5 flex items-center gap-1.5 text-[11.5px] text-muted">
                <span class="font-mono font-semibold" style="color:{p?.color}">{p?.short}</span>
                {shortDate(toDay(r.start_date))}–{shortDate(toDay(r.end_date))}
                <span class="rounded-full px-1.5 text-[10.5px] font-semibold {st.key === 'inhouse' ? 'bg-ok/15 text-ok' : st.soon ? 'bg-glow/25 text-ember' : 'bg-sunk text-muted'}">{st.label}</span>
              </span>
              <span class="mt-1 line-clamp-1 text-[12.5px] {t?.unread ? 'text-ink' : 'text-ink-2/80'}">
                {#if t}{t.last_direction === 'out' ? 'You: ' : t.last_direction === 'note' ? 'Note: ' : ''}{t.last_body}{:else}<em class="text-muted">No messages yet — say hello</em>{/if}
              </span>
            </span>
            {#if t?.unread}<span class="mt-1 h-2 w-2 shrink-0 rounded-full bg-ember"></span>{/if}
          </button>
        </li>
      {:else}
        <li class="px-6 py-14 text-center">
          <div class="mx-auto grid h-12 w-12 place-items-center rounded-full bg-sunk text-muted"><Icon name="inbox" size={22} /></div>
          <p class="mt-3 font-display text-[17px]">All caught up</p>
          <p class="mt-1 text-[12.5px] text-muted">Nothing matches this filter.</p>
        </li>
      {/each}
    </ul>
    <div class="hidden border-t border-line px-5 py-2.5 text-[11px] text-muted md:block">
      <span class="kbd">J</span><span class="kbd">K</span> navigate · <span class="kbd">R</span> reply · <span class="kbd">⌘J</span> templates
    </div>
  </aside>

  <!-- Conversation -->
  <div class="flex min-h-0 flex-col bg-paper {active ? 'flex' : 'hidden md:flex'}">
    {#if res && prop}
      <header class="flex items-center gap-3 border-b border-line bg-panel/70 px-5 py-3.5 backdrop-blur md:px-6">
        <button class="rounded-lg p-1 text-muted hover:bg-sunk md:hidden" onclick={() => (store.activeThread = null)} aria-label="Back to list"><Icon name="left" size={18} /></button>
        <div class="min-w-0">
          <h2 class="truncate font-display text-[20px] leading-tight font-[560]">{res.guest_name}</h2>
          <p class="truncate text-[12.5px] text-muted">{prop.name} · {longDate(toDay(res.start_date))} → {longDate(toDay(res.end_date))}</p>
        </div>
        <button class="btn ml-auto" onclick={() => ui.openEdit(res.id)}><Icon name="calendar" size={15} /> <span class="hidden sm:inline">Reservation</span></button>
      </header>

      <div bind:this={scroller} class="scroll-thin min-h-0 flex-1 space-y-2 overflow-y-auto px-5 py-6 md:px-10">
        {#if !msgs}
          <div class="space-y-3">{#each [1, 2, 3] as i (i)}<div class="h-12 w-2/3 animate-pulse rounded-2xl bg-sunk {i % 2 ? '' : 'ml-auto'}"></div>{/each}</div>
        {:else if msgs.length === 0}
          <div class="grid h-full place-items-center text-center">
            <div>
              <div class="mx-auto grid h-14 w-14 place-items-center rounded-full bg-glow/25 text-ember"><Icon name="chat" size={24} /></div>
              <p class="mt-3 font-display text-[19px]">Start the conversation</p>
              <p class="mt-1 max-w-xs text-[13px] text-muted">Press <span class="kbd">⌘J</span> to drop in a template — variables like the guest's name and Wi-Fi fill in automatically.</p>
            </div>
          </div>
        {:else}
          {#each msgs as m, i (m.id)}
            {#if i === 0 || dayLabel(msgs[i - 1].sent_at) !== dayLabel(m.sent_at)}
              <div class="flex items-center gap-3 py-2 text-[11px] font-semibold tracking-wider text-muted uppercase">
                <span class="h-px flex-1 bg-line"></span>{dayLabel(m.sent_at)}<span class="h-px flex-1 bg-line"></span>
              </div>
            {/if}
            {#if m.direction === 'note'}
              <div class="mx-auto max-w-md rounded-xl border border-dashed border-glow bg-glow/10 px-3.5 py-2 text-[13px] text-ink-2">
                <span class="mr-1 text-[10.5px] font-bold tracking-wider text-ember uppercase">Internal note</span>{m.body}
                <span class="ml-2 text-[10.5px] text-muted">{time(m.sent_at)}</span>
              </div>
            {:else}
              <div class="flex {m.direction === 'out' ? 'justify-end' : 'justify-start'}">
                <div class="max-w-[78%] md:max-w-[62%]">
                  <div
                    class="rounded-2xl px-3.5 py-2.5 text-[14px] leading-relaxed whitespace-pre-wrap shadow-[0_1px_1px_rgba(31,27,22,0.06)]
                    {m.direction === 'out' ? 'rounded-br-md bg-ink text-paper' : 'rounded-bl-md border border-line bg-white text-ink'}"
                  >{m.body}</div>
                  <div class="mt-1 px-1 text-[10.5px] text-muted {m.direction === 'out' ? 'text-right' : ''}">{time(m.sent_at)}</div>
                </div>
              </div>
            {/if}
          {/each}
        {/if}
      </div>

      <!-- Composer -->
      <div class="border-t border-line bg-panel px-4 py-3 md:px-6">
        {#if preview}
          <div class="mb-2 rounded-lg border border-line bg-white px-3 py-2 text-[13px] leading-relaxed whitespace-pre-wrap text-ink-2">
            <span class="mr-1 text-[10px] font-bold tracking-wider text-muted uppercase">Preview</span>
            {#each preview as part, i (i)}{#if part.kind === 'lit'}{part.text}{:else if part.kind === 'var'}<mark class="rounded bg-glow/35 px-0.5 text-ink">{part.text}</mark>{:else}<mark class="rounded bg-danger/15 px-0.5 text-danger line-through">{part.text}</mark>{/if}{/each}
          </div>
        {/if}
        <div class="relative rounded-xl border bg-white transition focus-within:ring-3 {asNote ? 'border-glow focus-within:ring-glow/30' : 'border-line-strong focus-within:border-ember focus-within:ring-glow/25'}">
          <label for="composer" class="sr-only">{asNote ? 'Internal note' : `Message to ${res.guest_name}`}</label>
          <textarea
            id="composer"
            bind:this={composer}
            bind:value={draft}
            rows="3"
            class="block w-full resize-none rounded-xl bg-transparent px-3.5 pt-3 text-[14px] outline-none placeholder:text-muted/70"
            placeholder={asNote ? 'Note for your team — the guest never sees this' : `Reply to ${res.guest_name.split(' ')[0]}…  Use {{first_name}}, {{wifi}}…`}
            onkeydown={(e) => {
              if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); send(); }
              if (e.key === 'Escape') composer?.blur();
            }}
            oninput={() => (composeError = '')}
            aria-invalid={!!composeError}
            aria-describedby="compose-err"
          ></textarea>
          <div class="flex items-center gap-1.5 px-2 pb-2">
            <div class="relative">
              <button class="btn py-1 text-[12px]" onclick={() => { pickerOpen = !pickerOpen; pickerIdx = 0; }} aria-expanded={pickerOpen}>
                <Icon name="spark" size={14} /> Templates <span class="kbd">⌘J</span>
              </button>
              {#if pickerOpen}
                <div class="absolute bottom-full left-0 z-30 mb-2 w-80 overflow-hidden rounded-xl border border-line-strong bg-white shadow-[0_16px_40px_-12px_rgba(31,27,22,0.35)]" role="listbox">
                  {#each store.templates as t, i (t.id)}
                    <button
                      role="option"
                      aria-selected={i === pickerIdx}
                      class="block w-full border-b border-line/60 px-3.5 py-2.5 text-left last:border-0 {i === pickerIdx ? 'bg-glow/15' : 'hover:bg-sunk/60'}"
                      onmouseenter={() => (pickerIdx = i)}
                      onclick={() => insertTemplate(t)}
                    >
                      <span class="block text-[13px] font-semibold">{t.name}</span>
                      <span class="line-clamp-2 text-[12px] text-muted">{render(t.body, res)}</span>
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
            <label class="ml-1 flex cursor-pointer items-center gap-1.5 text-[12px] font-medium text-ink-2">
              <input type="checkbox" bind:checked={asNote} class="accent-ember" /> Internal note
            </label>
            <button class="btn-primary ml-auto" disabled={sending} onclick={send}>
              <Icon name={asNote ? 'note' : 'send'} size={14} /> {asNote ? 'Add note' : 'Send'} <span class="rounded bg-white/15 px-1 font-mono text-[10.5px]">⌘↵</span>
            </button>
          </div>
        </div>
        {#if composeError}<p id="compose-err" class="field-error" role="alert"><Icon name="alert" size={13} />{composeError}</p>{/if}
      </div>
    {:else}
      <div class="grid flex-1 place-items-center text-muted">Select a conversation</div>
    {/if}
  </div>

  <!-- Context -->
  {#if res && prop}
    {@const st = stage(res)}
    {@const s = toDay(res.start_date)}
    {@const e = toDay(res.end_date)}
    {@const pct = Math.max(0, Math.min(100, ((store.today - s) / Math.max(1, e - s)) * 100))}
    <aside class="scroll-thin hidden min-h-0 overflow-y-auto border-l border-line bg-panel p-5 xl:block">
      <div class="overflow-hidden rounded-2xl border border-line bg-white">
        <div class="relative h-24 p-4 text-white" style="background: linear-gradient(135deg, {prop.color}, color-mix(in oklab, {prop.color} 60%, #1f1b16))">
          <p class="text-[10.5px] font-bold tracking-[0.14em] uppercase opacity-80">{prop.city}</p>
          <p class="font-display text-[20px] leading-tight font-[560]">{prop.name}</p>
          <span class="absolute right-3 bottom-3 rounded-full bg-white/20 px-2 py-0.5 text-[10.5px] font-semibold backdrop-blur">{channelLabel(res.channel)}</span>
        </div>
        <dl class="grid grid-cols-2 gap-y-2 p-4 text-[12.5px]">
          <dt class="text-muted">Check-in</dt><dd class="text-right font-medium">{longDate(s)} · {prop.checkin_time}</dd>
          <dt class="text-muted">Check-out</dt><dd class="text-right font-medium">{longDate(e)} · {prop.checkout_time}</dd>
          <dt class="text-muted">Nights</dt><dd class="text-right font-medium">{e - s}</dd>
          <dt class="text-muted">Guests</dt><dd class="text-right font-medium">{res.guests} of {prop.max_guests}</dd>
          <dt class="text-muted">Total</dt><dd class="text-right font-display text-[16px] font-[600]">{money(res.total)}</dd>
        </dl>
        <div class="border-t border-line px-4 py-3">
          <div class="mb-1.5 flex justify-between text-[11px] font-semibold text-muted"><span>Booked</span><span>{st.label}</span><span>Out</span></div>
          <div class="h-1.5 rounded-full bg-sunk"><div class="h-1.5 rounded-full bg-ember transition-all" style="width:{pct}%"></div></div>
        </div>
      </div>
      {#if res.notes}
        <div class="mt-4 rounded-xl border border-dashed border-line-strong p-3 text-[12.5px] text-ink-2"><p class="eyebrow mb-1">Notes</p>{res.notes}</div>
      {/if}
      <div class="mt-4 rounded-xl bg-sunk/70 p-3 text-[12px] text-ink-2">
        <p class="eyebrow mb-1.5">Wi-Fi</p>
        <p class="font-mono">{prop.wifi}</p>
      </div>
      <p class="mt-4 text-[11px] leading-relaxed text-muted">Messages are stored in your Porchlight database. Hook up an email/SMS webhook to deliver them — see the README.</p>
    </aside>
  {/if}
</section>
