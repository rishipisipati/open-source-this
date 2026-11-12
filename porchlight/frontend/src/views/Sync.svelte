<script lang="ts">
  import { store, ApiError } from '../lib/store.svelte';
  import { toDay } from '../lib/dates';
  import { CHANNELS, type Channel } from '../lib/types';
  import Icon from '../lib/Icon.svelte';

  let openId = $state<string | null>(null);
  let ics = $state('');
  let channel = $state<Channel>('airbnb');
  let busy = $state(false);
  let err = $state('');
  let result = $state<{ imported: number; updated: number; conflicts: unknown[] } | null>(null);
  let copied = $state<string | null>(null);

  const feedUrl = (token: string) => `${location.origin}/ical/${token}.ics`;

  const stats = $derived(
    new Map(
      store.properties.map((p) => {
        const list = store.reservations.filter((r) => r.property_id === p.id && toDay(r.end_date) >= store.today);
        return [p.id, { upcoming: list.length, imported: list.filter((r) => r.external_uid).length }];
      }),
    ),
  );

  async function copy(token: string) {
    try {
      await navigator.clipboard.writeText(feedUrl(token));
      copied = token;
      setTimeout(() => (copied = null), 1600);
    } catch {
      store.toast('error', 'Clipboard blocked — select the URL and copy it manually');
    }
  }

  async function runImport(pid: string) {
    err = '';
    result = null;
    if (!ics.includes('BEGIN:VCALENDAR')) {
      err = 'Paste the whole calendar file — it should start with BEGIN:VCALENDAR';
      return;
    }
    busy = true;
    try {
      result = await store.importIcal(pid, ics, channel);
      store.toast('ok', `Imported ${result.imported}, updated ${result.updated}`);
    } catch (e) {
      err = e instanceof ApiError ? e.body.error : 'Import failed';
    } finally {
      busy = false;
    }
  }

  async function loadFile(ev: Event) {
    const f = (ev.target as HTMLInputElement).files?.[0];
    if (f) ics = await f.text();
  }
</script>

<section class="scroll-thin h-full overflow-y-auto">
  <div class="mx-auto max-w-4xl px-5 py-6 md:px-8">
    <p class="eyebrow">Channel sync</p>
    <h1 class="font-display text-[34px] leading-none font-[560] tracking-[-0.02em]">Calendars, in the open</h1>
    <p class="mt-3 max-w-2xl text-[14px] leading-relaxed text-ink-2">
      Every listing publishes a standard iCalendar feed. Paste it into Airbnb, Vrbo or Booking.com and they'll block your dates
      automatically. Bring their feeds back here to see every booking on one timeline. No API keys, no per-listing fees — just
      RFC&nbsp;5545.
    </p>

    <ul class="mt-6 space-y-3">
      {#each store.properties as p (p.id)}
        {@const st = stats.get(p.id)}
        <li class="overflow-hidden rounded-2xl border border-line bg-panel">
          <div class="flex flex-wrap items-center gap-4 p-4">
            <span class="grid h-11 w-11 place-items-center rounded-xl font-mono text-[12px] font-bold text-white" style="background:{p.color}">{p.short}</span>
            <div class="min-w-0 flex-1">
              <p class="font-display text-[17px] font-[560]">{p.name}</p>
              <p class="text-[12px] text-muted">{p.city} · {st?.upcoming ?? 0} upcoming · {st?.imported ?? 0} from imported feeds</p>
            </div>
            <div class="flex items-center gap-2">
              <a class="btn" href={`/ical/${p.ical_token}.ics`} download="{p.short.toLowerCase()}.ics"><Icon name="download" size={15} /> .ics</a>
              <button class="btn" onclick={() => { openId = openId === p.id ? null : p.id; err = ''; result = null; ics = ''; }} aria-expanded={openId === p.id}>
                <Icon name="sync" size={15} /> Import feed
              </button>
            </div>
          </div>
          <div class="flex items-center gap-2 border-t border-line bg-white/60 px-4 py-2.5">
            <span class="text-[11px] font-semibold tracking-wider text-muted uppercase">Export URL</span>
            <code class="min-w-0 flex-1 truncate font-mono text-[12px] text-ink-2">{feedUrl(p.ical_token)}</code>
            <button class="btn py-1 text-[12px]" onclick={() => copy(p.ical_token)}>
              <Icon name={copied === p.ical_token ? 'check' : 'copy'} size={14} />{copied === p.ical_token ? 'Copied' : 'Copy'}
            </button>
          </div>
          {#if openId === p.id}
            <div class="space-y-3 border-t border-line bg-sunk/40 p-4">
              <div class="grid gap-3 sm:grid-cols-[1fr_180px]">
                <div>
                  <label class="field-label" for="ics-{p.id}">Calendar contents</label>
                  <textarea
                    id="ics-{p.id}"
                    class="field min-h-32 font-mono text-[12px]"
                    bind:value={ics}
                    placeholder={'BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20261201\n…'}
                    aria-invalid={!!err}
                    aria-describedby="ics-err-{p.id}"
                  ></textarea>
                  <p class="mt-1 text-[11.5px] text-muted">Paste an exported .ics, or <label class="cursor-pointer font-medium text-ember underline-offset-2 hover:underline">choose a file<input type="file" accept=".ics,text/calendar" class="sr-only" onchange={loadFile} /></label>. Re-importing updates events by UID.</p>
                </div>
                <div>
                  <label class="field-label" for="ch-{p.id}">Tag as channel</label>
                  <select id="ch-{p.id}" class="field" bind:value={channel}>
                    {#each CHANNELS as c (c.id)}<option value={c.id}>{c.label}</option>{/each}
                  </select>
                  <button class="btn-primary mt-3 w-full justify-center" disabled={busy} onclick={() => runImport(p.id)}>{busy ? 'Importing…' : 'Import events'}</button>
                </div>
              </div>
              {#if err}<p id="ics-err-{p.id}" class="field-error" role="alert"><Icon name="alert" size={13} />{err}</p>{/if}
              {#if result}
                <p class="rounded-lg bg-ok/10 px-3 py-2 text-[13px] text-ok">
                  <strong>{result.imported}</strong> new, <strong>{result.updated}</strong> updated{#if result.conflicts.length}, <strong class="text-danger">{result.conflicts.length}</strong> skipped because they overlap existing stays{/if}.
                </p>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  </div>
</section>
