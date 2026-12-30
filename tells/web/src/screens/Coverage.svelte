<script lang="ts">
  import ScreenHead from '../components/ScreenHead.svelte';
  import Table from '../components/Table.svelte';
  import { engine } from '../lib/engine.svelte';
  import { SOURCE_LABEL, month, num } from '../lib/format';
  import type { FileCategory, NoticeCode, SkipReason, ViewModel } from '../lib/protocol';
  import { ui } from '../lib/ui.svelte';
  let { view }: { view: ViewModel } = $props();
  const c = $derived(view.coverage);
  let input: HTMLInputElement;

  // Shared year axis for every source.
  const axis = $derived.by(() => {
    const months = c.bySource.flatMap((s) => s.spans.flatMap((x) => [x.range.from, x.range.to]));
    const ys = months.map((m) => Number(m.slice(0, 4)));
    const lo = Math.min(...ys);
    const hi = Math.max(...ys) + 1;
    return { lo, hi, years: Array.from({ length: Math.max(0, hi - lo) }, (_, i) => lo + i) };
  });
  const pos = (d: string) => {
    const y = Number(d.slice(0, 4));
    const m = Number(d.slice(5, 7)) - 1;
    const dd = Number(d.slice(8, 10) || '1') - 1;
    return (100 * (y - axis.lo + (m + dd / 31) / 12)) / Math.max(1, axis.hi - axis.lo);
  };

  const WHY: Record<SkipReason, string> = {
    html_export: 'HTML export, not JSON',
    truncated_json: 'Damaged',
    invalid_json: 'Damaged',
    empty: 'Empty',
    unknown_type: 'Unrecognized',
    too_large: 'Too large when unpacked',
    unsupported_compression: 'Compression not supported',
    encrypted_zip: 'Password protected',
    unreadable: 'Could not be read',
    engine_error: 'Reading it stopped unexpectedly',
    unrecognized_shape: 'Unrecognized',
  };
  const TYPE: Record<FileCategory, string> = {
    archive: 'Archive', messages: 'Messages', e2ee_messages: 'Encrypted messages', whatsapp_chat: 'WhatsApp chat',
    posts: 'Posts', comments: 'Comments', likes: 'Likes', story_interactions: 'Story interactions', views: 'Views',
    connections: 'Connections', ads: 'Ads information', interests: 'Interests', profile: 'Profile', media: 'Photo or video',
    other: 'Other',
  };
  const NOTICE: Record<NoticeCode, (n: number | null) => string> = {
    html_export: () => 'One export is in HTML. Request it again and choose JSON.',
    no_e2ee_download: () => 'Recent Messenger chats are missing. Add the encrypted chats download.',
    whatsapp_may_be_cut: () => 'A WhatsApp export can stop before the chat did, so its last message is treated as the end of the data, not the end of the chat.',
    android_minute_precision: () => 'Android WhatsApp times are precise to the minute only.',
    timezone_assumed: () => 'WhatsApp times have no timezone. They are read in the timezone you chose.',
    message_requests_skipped: (n) => `${num(n ?? 0)} message request ${n === 1 ? 'thread was' : 'threads were'} not read.`,
    filtered_threads_skipped: (n) => `${num(n ?? 0)} filtered ${n === 1 ? 'thread was' : 'threads were'} not read.`,
    unrecognized_whatsapp_lines: (n) => `${num(n ?? 0)} unrecognized WhatsApp ${n === 1 ? 'line' : 'lines'}.`,
    short_view_window: (n) => `View data covers only ${num(n ?? 0)} days.`,
  };
  const pendingWho = $derived(view.prompts.whoIsYou.filter((p) => p.answer === null).length);
</script>

<ScreenHead title="What's in here" />

<section>
  <h2 class="serif mb-4 text-xl">Coverage</h2>
  <div class="grid gap-3" role="img" aria-label="Date coverage by source">
    {#each c.bySource as s (s.source)}
      <div class="cov" aria-hidden="true">
        <span class="text-sm">{SOURCE_LABEL[s.source]}</span>
        <span class="track">
          {#each s.spans as sp (sp.exportId)}
            <span class="span" style:left="{pos(sp.range.from)}%" style:width="{Math.max(0.8, pos(sp.range.to) - pos(sp.range.from))}%"></span>
          {/each}
        </span>
        <span class="text-xs text-muted">{s.spans.map((sp) => `${month(sp.range.from)} to ${month(sp.range.to)}`).join('; ')}</span>
      </div>
    {/each}
    <div class="cov" aria-hidden="true">
      <span></span>
      <span class="axis">
        {#each axis.years as y (y)}<span class="tnum text-xs text-muted">{String(y).slice(2) === '00' || axis.years.length < 9 ? y : `’${String(y).slice(2)}`}</span>{/each}
      </span>
    </div>
  </div>
  <p class="mt-3 text-sm">
    Files read: {num(c.files.read)}. Skipped: {num(c.files.skipped)}. Recognised but not read (such as login records):
    {num(c.files.notUsed)}. Photos and videos never opened: {num(c.files.mediaIgnored)}.
  </p>
</section>

<section class="mt-12">
  <h2 class="serif mb-4 text-xl">Exports</h2>
  <div class="scroll-region" role="region" aria-label="Exports" tabindex="-1">
    <table class="data-table">
      <caption class="sr-only">Loaded exports</caption>
      <thead>
        <tr><th scope="col">Export</th><th scope="col" class="num">Messages</th><th scope="col">From</th><th scope="col">To</th><th scope="col"><span class="sr-only">Remove</span></th></tr>
      </thead>
      <tbody>
        {#each view.exports as e (e.exportId)}
          <tr>
            <th scope="row" class="font-normal"><bdi>{e.label}</bdi><span class="block text-xs text-muted">{SOURCE_LABEL[e.source]}{e.sample ? ', sample' : ''}</span></th>
            <td class="num">{num(e.counts.messages)}</td>
            <td>{e.range ? month(e.range.from) : '–'}</td>
            <td>{e.range ? month(e.range.to) : '–'}</td>
            <td class="text-right"><button type="button" class="btn btn-secondary" onclick={() => engine.removeExport(e.exportId)}>Remove <span class="sr-only"><bdi>{e.label}</bdi></span></button></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="mt-4 flex flex-wrap gap-3">
    <button type="button" class="btn btn-primary" onclick={() => input.click()}>Add files</button>
    {#if pendingWho > 0}
      <button type="button" class="btn btn-secondary" onclick={() => (ui.whoIsYouOpen = true)}>Which one is you?</button>
    {/if}
  </div>
  <input
    bind:this={input}
    class="sr-only"
    type="file"
    multiple
    accept=".zip,.json,.txt"
    autocomplete="off"
    tabindex="-1"
    aria-label="Add files"
    data-testid="add-input"
    onchange={(e) => {
      if (e.currentTarget.files) engine.addFiles(Array.from(e.currentTarget.files));
      e.currentTarget.value = '';
    }}
  />
  <p class="mt-3 text-xs text-muted">Removing an export does not touch your files on disk.</p>
</section>

<section class="mt-12">
  <h2 class="serif mb-4 text-xl">Skipped</h2>
  {#if c.skipped.length === 0}
    <p>Nothing was skipped.</p>
  {:else}
    <Table
      caption="Skipped files"
      head={['File type', 'Why', 'Where', 'Count']}
      rows={c.skipped.map((s) => [TYPE[s.category], WHY[s.reason] + (s.recordIndex !== null ? `, record ${num(s.recordIndex)}` : ''), s.path ?? '–', num(s.count)])}
      numeric={[3]}
    />
  {/if}
  {#if c.notices.length > 0}
    <h3 class="mt-8 mb-2 font-semibold">Notes</h3>
    <ul class="grid gap-1 text-sm">
      {#each c.notices as n, i (i)}<li>{n.source ? `${SOURCE_LABEL[n.source]}: ` : ''}{NOTICE[n.code](n.count)}</li>{/each}
    </ul>
  {/if}
</section>

<style>
  .cov { display: grid; grid-template-columns: 9rem minmax(0, 1fr); gap: 0.25rem 1rem; align-items: center; }
  .cov > :nth-child(3) { grid-column: 2; }
  .track { position: relative; height: 14px; background: var(--color-heat-0); border-radius: var(--radius-sm); }
  .span { position: absolute; top: 0; bottom: 0; background: var(--color-mark); border-radius: var(--radius-sm); }
  .axis { display: flex; justify-content: space-between; overflow: hidden; gap: 0.25rem; }
  @media (max-width: 39.99rem) { .axis span:nth-child(even) { visibility: hidden; } }
  @media (max-width: 39.99rem) { .cov { grid-template-columns: minmax(0, 1fr); } .cov > :nth-child(3) { grid-column: 1; } }
</style>
