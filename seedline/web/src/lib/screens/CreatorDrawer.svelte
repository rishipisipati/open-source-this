<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { api, call, type CreatorDetail, type Stage, type Schemas } from '../api/client';
  import Drawer from '../components/Drawer.svelte';
  import Button from '../components/Button.svelte';
  import Skeleton from '../components/Skeleton.svelte';
  import ErrorState from '../components/ErrorState.svelte';
  import StagePill from '../components/StagePill.svelte';
  import Icon from '../components/Icon.svelte';
  import Kbd from '../components/Kbd.svelte';
  import { useKeys } from '../stores/keys.svelte';
  import { toast } from '../stores/toast.svelte';
  import { ui, closeCreator } from '../stores/ui.svelte';
  import { bps, count, money, date, dateTime, humanize, initials } from '../format';

  type Order = Schemas['Order'];
  const STAGES: Stage[] = ['prospect', 'invited', 'accepted', 'sample_requested', 'sample_approved', 'shipped', 'posted', 'selling', 'declined', 'rejected', 'ghosted'];
  const TABS = ['Overview', 'Requests', 'Videos', 'Orders', 'Notes'] as const;
  type Tab = (typeof TABS)[number];

  let detail = $state<CreatorDetail | null>(null);
  let error = $state<unknown>(null);
  let tab = $state<Tab>('Overview');
  let heading: HTMLElement | null = $state(null);
  let notes = $state('');
  let savingNote = $state(false);
  let tagInput = $state('');
  let tagError = $state<string | null>(null);
  let tagEl: HTMLInputElement | null = $state(null);
  let noteEl: HTMLTextAreaElement | null = $state(null);
  let orders = $state<Order[] | null>(null);
  let ordersCursor = $state<string | null>(null);
  let ordersError = $state<unknown>(null);
  let moving = $state(false);

  async function load(id: number) {
    error = null;
    detail = null;
    orders = null;
    ordersCursor = null;
    try {
      const d = await call(api.GET('/api/v1/creators/{id}', { params: { path: { id } } }));
      if (ui.creatorId !== id) return;
      detail = d;
      notes = d.notes;
      await tick();
      heading?.focus();
    } catch (e) {
      error = e;
    }
  }
  $effect(() => {
    const id = ui.creatorId;
    if (id !== null) untrack(() => void load(id));
  });
  $effect(() => {
    if (tab === 'Orders' && detail && orders === null) untrack(() => void loadOrders());
  });

  async function loadOrders(more = false) {
    if (!detail) return;
    ordersError = null;
    try {
      const r = await call(
        api.GET('/api/v1/creators/{id}/orders', { params: { path: { id: detail.id }, query: { cursor: more ? (ordersCursor ?? undefined) : undefined, limit: 50 } } }),
      );
      orders = more ? [...(orders ?? []), ...r.items.filter((o) => !(orders ?? []).some((x) => x.id === o.id))] : r.items;
      ordersCursor = r.next_cursor;
    } catch (e) {
      ordersError = e;
    }
  }

  async function patch(body: Schemas['CreatorPatch'], success: string) {
    if (!detail) return false;
    try {
      detail = await call(api.PATCH('/api/v1/creators/{id}', { params: { path: { id: detail.id } }, body }));
      toast(success);
      return true;
    } catch (e) {
      toast(`Couldn't save. ${e instanceof Error ? e.message : ''}`, 'error');
      return false;
    }
  }
  async function moveStage(e: Event) {
    if (!detail) return;
    const stage = (e.currentTarget as HTMLSelectElement).value as Stage;
    if (stage === detail.stage) return;
    moving = true;
    await patch({ stage }, `Moved @${detail.handle} to ${humanize(stage).toLowerCase()}.`);
    moving = false;
  }
  async function saveNote() {
    savingNote = true;
    await patch({ notes }, 'Saved note');
    savingNote = false;
  }
  async function addTag(e: SubmitEvent) {
    e.preventDefault();
    if (!detail) return;
    const t = tagInput.trim().toLowerCase().replace(/\s+/g, '-');
    if (!/^[a-z0-9][a-z0-9-]{0,23}$/.test(t)) {
      tagError = 'Tags are lowercase letters, digits and dashes, up to 24 characters.';
      return;
    }
    if (detail.tags.includes(t)) {
      tagInput = '';
      return;
    }
    tagError = null;
    if (await patch({ tags: [...detail.tags, t] }, `Tagged @${detail.handle} ${t}`)) tagInput = '';
  }
  async function removeTag(t: string) {
    if (!detail) return;
    await patch({ tags: detail.tags.filter((x) => x !== t) }, `Removed tag ${t}`);
  }

  function step(d: number) {
    const list = ui.creatorList;
    const i = list.indexOf(ui.creatorId ?? -1);
    const next = list[i + d];
    if (i >= 0 && next !== undefined) ui.creatorId = next;
  }

  useKeys(() => ({
    escape: () => closeCreator(),
    '[': () => step(-1),
    ']': () => step(1),
    '1': () => {
      tab = 'Overview';
    },
    '2': () => {
      tab = 'Requests';
    },
    '3': () => {
      tab = 'Videos';
    },
    '4': () => {
      tab = 'Orders';
    },
    '5': () => {
      tab = 'Notes';
    },
    t: () => {
      tab = 'Overview';
      void tick().then(() => tagEl?.focus());
    },
    n: () => {
      tab = 'Notes';
      void tick().then(() => noteEl?.focus());
    },
  }));

  const costTotal = $derived(detail ? detail.roi.sample_cogs_cents + detail.roi.shipping_cents + detail.roi.commission_cents : 0);
  const scale = $derived(detail ? Math.max(1, costTotal, detail.attributed_gmv_cents) : 1);
  const pos = $derived(ui.creatorList.indexOf(ui.creatorId ?? -1));
</script>

<Drawer label="Creator details" onclose={closeCreator}>
  {#snippet header()}
    {#if detail}
      <div class="flex items-center gap-3">
        <span class="grid size-9 shrink-0 place-items-center rounded-full bg-accent-subtle text-sm font-semibold text-accent-fg" aria-hidden="true">{initials(detail.display_name)}</span>
        <div class="min-w-0">
          <h2 bind:this={heading} tabindex="-1" class="num truncate text-base font-semibold focus:outline-none">@{detail.handle}</h2>
          <p class="truncate text-sm text-fg-muted">{detail.display_name} · {detail.tier}</p>
        </div>
      </div>
      <div class="mt-3 flex items-center gap-2">
        <StagePill stage={detail.stage} />
        <label class="sr-only" for="move-stage">Move stage</label>
        <select id="move-stage" class="field h-7 text-xs" value={detail.stage} onchange={moveStage} disabled={moving}>
          {#each STAGES as s (s)}<option value={s}>{s === detail.stage ? `Move stage (${humanize(s)})` : humanize(s)}</option>{/each}
        </select>
        {#if ui.creatorList.length > 1 && pos >= 0}
          <span class="ml-auto flex items-center gap-1 text-xs text-fg-muted"><Kbd keys={['[', ']']} /> <span class="num">{pos + 1}/{ui.creatorList.length}</span></span>
        {/if}
      </div>
    {:else}
      <h2 bind:this={heading} tabindex="-1" class="text-base font-semibold focus:outline-none">Creator</h2>
    {/if}
  {/snippet}

  {#if error}
    <ErrorState message="Couldn't load this creator. Retry" {error} onretry={() => ui.creatorId !== null && load(ui.creatorId)} />
  {:else if !detail}
    <div class="flex flex-col gap-3 p-5" aria-busy="true"><Skeleton class="h-8" /><Skeleton class="h-24" /><Skeleton class="h-40" /></div>
  {:else}
    <div role="tablist" aria-label="Creator sections" class="flex gap-1 border-b border-border px-4">
      {#each TABS as t, i (t)}
        <button
          type="button"
          role="tab"
          id="ctab-{t}"
          aria-selected={tab === t}
          aria-controls="cpanel"
          tabindex={tab === t ? 0 : -1}
          class="relative h-9 px-2 text-sm {tab === t ? 'font-[550] text-fg shadow-[inset_0_-2px_0_var(--color-accent)]' : 'text-fg-muted hover:text-fg'}"
          onclick={() => (tab = t)}
          onkeydown={(e) => {
            if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
              e.preventDefault();
              const n = TABS[(i + (e.key === 'ArrowRight' ? 1 : TABS.length - 1)) % TABS.length]!;
              tab = n;
              document.getElementById(`ctab-${n}`)?.focus();
            }
          }}>{t} <span class="num text-2xs text-fg-muted">{i + 1}</span></button
        >
      {/each}
    </div>
    <div id="cpanel" role="tabpanel" aria-labelledby="ctab-{tab}" class="p-5">
      {#if tab === 'Overview'}
        <dl class="grid grid-cols-3 gap-x-4 gap-y-3 text-sm">
          <div><dt class="label">Followers</dt><dd class="num">{count(detail.followers)}</dd></div>
          <div><dt class="label">Avg views</dt><dd class="num">{count(detail.avg_views)}</dd></div>
          <div><dt class="label">Posting rate</dt><dd class="num">{bps(detail.posting_rate_bps)}</dd></div>
          <div><dt class="label">GMV 30d</dt><dd class="num">{money(detail.gmv_30d_cents)}</dd></div>
          <div><dt class="label">Open samples</dt><dd class="num">{count(detail.open_samples)}</dd></div>
          <div><dt class="label">Categories</dt><dd class="truncate">{detail.categories.join(', ') || '—'}</dd></div>
        </dl>

        <section class="mt-5" aria-labelledby="roi-h">
          <div class="mb-2 flex items-baseline justify-between">
            <h3 id="roi-h" class="label">ROI breakdown</h3>
            <span class="num text-lg {detail.roi_bps !== null && detail.roi_bps < 10000 ? 'text-danger-fg' : 'text-success-fg'}">{bps(detail.roi_bps, 'roi')}</span>
          </div>
          <div class="flex flex-col gap-2" role="img" aria-label="Cost {money(costTotal)}: sample COGS {money(detail.roi.sample_cogs_cents)}, shipping {money(detail.roi.shipping_cents)}, commission {money(detail.roi.commission_cents)}. Attributed GMV {money(detail.attributed_gmv_cents)}.">
            <div class="flex items-center gap-2">
              <span class="w-12 text-xs text-fg-muted">Cost</span>
              <div class="flex h-4 flex-1 overflow-hidden rounded-xs bg-surface-sunken">
                <span class="h-full bg-chart-3" style:width="{(detail.roi.sample_cogs_cents / scale) * 100}%"></span>
                <span class="h-full bg-chart-4" style:width="{(detail.roi.shipping_cents / scale) * 100}%"></span>
                <span class="h-full bg-chart-5" style:width="{(detail.roi.commission_cents / scale) * 100}%"></span>
              </div>
              <span class="num w-16 text-right text-sm">{money(costTotal)}</span>
            </div>
            <div class="flex items-center gap-2">
              <span class="w-12 text-xs text-fg-muted">GMV</span>
              <div class="h-4 flex-1 overflow-hidden rounded-xs bg-surface-sunken"><span class="block h-full bg-chart-1" style:width="{(detail.attributed_gmv_cents / scale) * 100}%"></span></div>
              <span class="num w-16 text-right text-sm">{money(detail.attributed_gmv_cents)}</span>
            </div>
          </div>
          <ul class="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-fg-muted">
            <li class="flex items-center gap-1.5"><span class="size-2 rounded-xs bg-chart-3" aria-hidden="true"></span>COGS <span class="num">{money(detail.roi.sample_cogs_cents, 'unit')}</span></li>
            <li class="flex items-center gap-1.5"><span class="size-2 rounded-xs bg-chart-4" aria-hidden="true"></span>Shipping <span class="num">{money(detail.roi.shipping_cents, 'unit')}</span></li>
            <li class="flex items-center gap-1.5"><span class="size-2 rounded-xs bg-chart-5" aria-hidden="true"></span>Commission <span class="num">{money(detail.roi.commission_cents, 'unit')}</span></li>
            <li>Payback <span class="num text-fg">{detail.roi.payback_days === null ? 'not yet' : `${detail.roi.payback_days} days`}</span></li>
          </ul>
        </section>

        <section class="mt-5" aria-labelledby="tags-h">
          <h3 id="tags-h" class="label mb-2">Tags</h3>
          <ul class="mb-2 flex flex-wrap gap-1.5">
            {#each detail.tags as t (t)}
              <li class="chip chip-plain gap-1">{t}<button type="button" class="grid size-4 place-items-center rounded-xs hover:text-danger-fg" aria-label="Remove tag {t}" onclick={() => removeTag(t)}><Icon name="x" size={10} /></button></li>
            {:else}
              <li class="text-xs text-fg-muted">No tags yet.</li>
            {/each}
          </ul>
          <form class="flex items-start gap-2" onsubmit={addTag}>
            <div class="flex-1">
              <label for="tag-in" class="sr-only">Add tag</label>
              <input id="tag-in" bind:this={tagEl} bind:value={tagInput} class="field h-7 w-full text-xs" placeholder="Add tag  (t)" maxlength="24" aria-invalid={tagError ? 'true' : undefined} aria-describedby={tagError ? 'tag-err' : undefined} />
              {#if tagError}<p id="tag-err" class="mt-1 text-xs text-danger-fg">{tagError}</p>{/if}
            </div>
            <Button size="sm" type="submit">Add</Button>
          </form>
        </section>

        <section class="mt-5" aria-labelledby="tl-h">
          <h3 id="tl-h" class="label mb-2">Stage timeline</h3>
          <ol class="relative ml-1.5 border-l border-border">
            {#each detail.timeline as ev, i (i)}
              <li class="relative pb-3 pl-4">
                <span class="absolute top-1.5 -left-[4.5px] size-2 rounded-full {i === detail.timeline.length - 1 ? 'bg-accent' : 'bg-border-strong'}" aria-hidden="true"></span>
                <div class="flex items-center gap-2"><StagePill stage={ev.stage} /><span class="num text-xs text-fg-muted">{dateTime(ev.at)}</span></div>
                <p class="mt-0.5 text-xs text-fg-muted">by {ev.actor}</p>
              </li>
            {:else}
              <li class="pl-4 text-xs text-fg-muted">No stage changes yet.</li>
            {/each}
          </ol>
        </section>
      {:else if tab === 'Requests'}
        {#if detail.requests.length === 0}<p class="text-sm text-fg-muted">No sample requests yet.</p>{:else}
          <table class="w-full text-sm">
            <thead><tr class="label"><th scope="col" class="py-1 text-left">Product</th><th scope="col" class="text-left">Requested</th><th scope="col" class="text-left">Status</th><th scope="col" class="text-right">GMV</th></tr></thead>
            <tbody>
              {#each detail.requests as r (r.id)}
                <tr class="h-9 border-t border-border"><td>{r.product_name}</td><td class="num text-xs text-fg-muted">{date(r.requested_at)}</td><td>{humanize(r.status)}</td><td class="num text-right">{money(r.attributed_gmv_cents)}</td></tr>
              {/each}
            </tbody>
          </table>
        {/if}
      {:else if tab === 'Videos'}
        {#if detail.videos.length === 0}<p class="text-sm text-fg-muted">No videos posted yet.</p>{:else}
          <table class="w-full text-sm">
            <thead><tr class="label"><th scope="col" class="py-1 text-left">Product</th><th scope="col" class="text-left">Posted</th><th scope="col" class="text-right">Views</th><th scope="col" class="text-right">Orders</th><th scope="col" class="text-right">GMV</th></tr></thead>
            <tbody>
              {#each detail.videos as v (v.id)}
                <tr class="h-9 border-t border-border"><td class="truncate">{v.product_name}</td><td class="num text-xs text-fg-muted">{date(v.posted_at)}</td><td class="num text-right">{count(v.views)}</td><td class="num text-right">{count(v.orders)}</td><td class="num text-right">{money(v.gmv_cents)}</td></tr>
              {/each}
            </tbody>
          </table>
        {/if}
      {:else if tab === 'Orders'}
        {#if ordersError}<ErrorState message="Couldn't load orders. Retry" error={ordersError} onretry={() => loadOrders()} />
        {:else if orders === null}<Skeleton class="h-32" />
        {:else if orders.length === 0}<p class="text-sm text-fg-muted">No orders from this creator's videos yet.</p>
        {:else}
          <table class="w-full text-sm">
            <thead><tr class="label"><th scope="col" class="py-1 text-left">Date</th><th scope="col" class="text-left">Product</th><th scope="col" class="text-right">Qty</th><th scope="col" class="text-right">GMV</th><th scope="col" class="text-right">Comm.</th></tr></thead>
            <tbody>
              {#each orders as o (o.id)}
                <tr class="h-9 border-t border-border {o.attributed ? '' : 'text-fg-muted'}">
                  <td class="num text-xs">{date(o.ordered_at)}</td><td class="truncate">{o.product_name}{#if !o.attributed}<span class="ml-1 text-2xs text-fg-muted">not attributed</span>{/if}</td>
                  <td class="num text-right">{o.qty}</td><td class="num text-right">{money(o.gmv_cents, 'unit')}</td><td class="num text-right">{money(o.commission_cents, 'unit')}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          {#if ordersCursor}<div class="mt-2"><Button size="sm" variant="ghost" onclick={() => loadOrders(true)}>Load more</Button></div>{/if}
        {/if}
      {:else}
        <label for="note-in" class="label mb-2 block">Notes</label>
        <textarea id="note-in" bind:this={noteEl} bind:value={notes} rows="8" maxlength="4000" class="field w-full py-2 text-sm"></textarea>
        <div class="mt-2 flex items-center gap-2">
          <Button variant="primary" loading={savingNote} disabled={notes === detail.notes} onclick={saveNote}>Save note</Button>
          <span class="num text-xs text-fg-muted">{notes.length}/4000</span>
        </div>
      {/if}
    </div>
  {/if}
</Drawer>
