<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { api, call, ApiError, isAbort, type AudienceFilter, type Campaign, type OutboxMessage, type Product, type Stage, type Tier, type Schemas } from '../api/client';
  import Button from '../components/Button.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Input from '../components/Input.svelte';
  import Select from '../components/Select.svelte';
  import MultiSelect from '../components/MultiSelect.svelte';
  import Segmented from '../components/Segmented.svelte';
  import Skeleton from '../components/Skeleton.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import ErrorState from '../components/ErrorState.svelte';
  import Pill, { type Tone } from '../components/Pill.svelte';
  import Kbd from '../components/Kbd.svelte';
  import Icon from '../components/Icon.svelte';
  import { useKeys } from '../stores/keys.svelte';
  import { toast } from '../stores/toast.svelte';
  import { bps, count, dateTime, humanize } from '../format';

  type CampaignStatus = Schemas['CampaignStatus'];
  type OutboxState = Schemas['OutboxState'];
  type TemplatePreview = Schemas['TemplatePreview'];
  const TIERS: Tier[] = ['nano', 'micro', 'mid', 'macro'];
  const STAGES: Stage[] = ['prospect', 'invited', 'accepted', 'sample_requested', 'sample_approved', 'shipped', 'posted', 'selling', 'declined', 'rejected', 'ghosted'];
  const VARIABLES = ['handle', 'first_name', 'product', 'commission'] as const;
  const STATUS_TONE: Record<CampaignStatus, Tone> = { draft: 'neutral', running: 'success', paused: 'warn', done: 'info' };
  const OUTBOX_TONE: Record<OutboxState, Tone> = { queued: 'neutral', sent: 'info', accepted: 'success', declined: 'danger' };
  const DEFAULT_TEMPLATE = 'Hi {{first_name}}, we love your videos. Want a free {{product}} to try? You earn {{commission}} on every sale.';

  let campaigns = $state<Campaign[]>([]);
  let products = $state<Product[]>([]);
  let loading = $state(true);
  let error = $state<unknown>(null);
  let selectedId = $state<number | null>(null);
  let composing = $state(false);

  // composer
  let name = $state('');
  let productId = $state(0);
  let tiers = $state<Tier[]>([]);
  let stages = $state<Stage[]>(['prospect']);
  let categories = $state<string[]>([]);
  let roiMin = $state('');
  let template = $state(DEFAULT_TEMPLATE);
  let dailyCap = $state('25');
  let nameError = $state<string | null>(null);
  let capError = $state<string | null>(null);
  let templateError = $state<string | null>(null);
  let saving = $state(false);
  let launching = $state(false);
  let pausing = $state(false);

  let audienceCount = $state<number | null>(null);
  let countPending = $state(false);
  let preview = $state<TemplatePreview | null>(null);
  let previewError = $state<string | null>(null);
  let sampleIndex = $state(0);
  let templateEl: HTMLTextAreaElement | null = $state(null);
  let nameEl: HTMLInputElement | null = $state(null);

  let outbox = $state<OutboxMessage[] | null>(null);
  let outboxCursor = $state<string | null>(null);
  let outboxFilter = $state<OutboxState | 'all'>('all');
  let outboxError = $state<unknown>(null);

  const selected = $derived(campaigns.find((c) => c.id === selectedId) ?? null);
  const locked = $derived(!!selected && selected.status !== 'draft');
  const editable = $derived(!selected || selected.status === 'draft' || selected.status === 'paused');
  const categoryOptions = $derived([...new Set(products.map((p) => p.category))].sort().map((c) => ({ value: c, label: c })));
  const roiMinBps = $derived.by(() => {
    const n = Number(roiMin.trim());
    return roiMin.trim() === '' || !Number.isFinite(n) || n < 0 ? null : Math.round(n * 10000);
  });
  const audience = $derived<AudienceFilter>({ tiers, stages, categories, roi_min_bps: roiMinBps, roi_max_bps: null });
  const audienceJson = $derived(JSON.stringify(audience));
  const unknownVars = $derived(preview?.unknown_variables ?? []);

  async function load() {
    loading = true;
    error = null;
    try {
      const [c, p] = await Promise.all([call(api.GET('/api/v1/campaigns')), call(api.GET('/api/v1/products'))]);
      campaigns = c.items;
      products = p.items;
      if (selectedId === null && !composing && campaigns[0]) select(campaigns[0]);
    } catch (e) {
      error = e;
    } finally {
      loading = false;
    }
  }
  load();

  function fill(c: Campaign | null) {
    name = c?.name ?? '';
    productId = c?.product_id ?? products[0]?.id ?? 0;
    tiers = [...(c?.audience.tiers ?? [])];
    stages = c ? [...(c.audience.stages ?? [])] : ['prospect'];
    categories = [...(c?.audience.categories ?? [])];
    roiMin = c?.audience.roi_min_bps ? String(c.audience.roi_min_bps / 10000) : '';
    template = c?.template ?? DEFAULT_TEMPLATE;
    dailyCap = String(c?.daily_cap ?? 25);
    nameError = capError = templateError = null;
    sampleIndex = 0;
  }
  function select(c: Campaign) {
    selectedId = c.id;
    composing = false;
    fill(c);
    outboxFilter = 'all';
    void loadOutbox();
  }
  async function newCampaign() {
    selectedId = null;
    composing = true;
    fill(null);
    outbox = null;
    await tick();
    nameEl?.focus();
  }

  async function loadOutbox(more = false) {
    if (selectedId === null) return;
    outboxError = null;
    if (!more) outbox = null;
    try {
      const r = await call(
        api.GET('/api/v1/campaigns/{id}/outbox', {
          params: {
            path: { id: selectedId },
            query: { state: outboxFilter === 'all' ? undefined : outboxFilter, cursor: more ? (outboxCursor ?? undefined) : undefined, limit: 50 },
          },
        }),
      );
      outbox = more ? [...(outbox ?? []), ...r.items.filter((m) => !(outbox ?? []).some((x) => x.id === m.id))] : r.items;
      outboxCursor = r.next_cursor;
    } catch (e) {
      outboxError = e;
    }
  }

  // Live audience count, debounced 150 ms.
  let countCtl: AbortController | null = null;
  $effect(() => {
    const body = audienceJson;
    if (loading) return;
    untrack(() => (countPending = true));
    const t = setTimeout(async () => {
      countCtl?.abort();
      countCtl = new AbortController();
      try {
        const r = await call(api.POST('/api/v1/campaigns/audience-preview', { body: JSON.parse(body) as AudienceFilter, signal: countCtl.signal }));
        audienceCount = r.count;
        countPending = false;
      } catch (e) {
        if (!isAbort(e)) {
          audienceCount = null;
          countPending = false;
        }
      }
    }, 150);
    return () => clearTimeout(t);
  });

  // Template preview for the Nth matching creator, debounced 150 ms.
  let previewCtl: AbortController | null = null;
  $effect(() => {
    const body = { template, product_id: productId, audience: JSON.parse(audienceJson) as AudienceFilter, sample_index: sampleIndex };
    if (loading || !productId) return;
    const t = setTimeout(async () => {
      previewCtl?.abort();
      previewCtl = new AbortController();
      try {
        preview = await call(api.POST('/api/v1/campaigns/template-preview', { body, signal: previewCtl.signal }));
        previewError = null;
      } catch (e) {
        if (!isAbort(e)) previewError = e instanceof Error ? e.message : 'Preview failed';
      }
    }, 150);
    return () => clearTimeout(t);
  });

  async function insertVar(v: string) {
    const el = templateEl;
    const token = `{{${v}}}`;
    if (!el) {
      template += token;
      return;
    }
    const start = el.selectionStart ?? template.length;
    const end = el.selectionEnd ?? template.length;
    template = template.slice(0, start) + token + template.slice(end);
    await tick();
    el.focus();
    el.setSelectionRange(start + token.length, start + token.length);
  }

  function validate(): Schemas['CampaignInput'] | null {
    nameError = name.trim() ? null : 'Name the campaign.';
    const cap = Number(dailyCap);
    capError = Number.isInteger(cap) && cap >= 1 && cap <= 500 ? null : 'Daily cap is a whole number from 1 to 500.';
    templateError = !template.trim()
      ? 'Write a message.'
      : unknownVars.length
        ? `Template uses {{${unknownVars[0]}}}, which isn't a known variable.`
        : null;
    if (nameError || capError || templateError || !productId) return null;
    return { name: name.trim(), product_id: productId, audience: $state.snapshot(audience) as AudienceFilter, template, daily_cap: cap };
  }

  function applyServerErrors(e: unknown) {
    if (e instanceof ApiError && e.status === 422 && e.problem?.errors?.length) {
      for (const err of e.problem.errors) {
        if (err.pointer.startsWith('/template')) templateError = err.message;
        else if (err.pointer.startsWith('/name')) nameError = err.message;
        else if (err.pointer.startsWith('/daily_cap')) capError = err.message;
      }
      return true;
    }
    return false;
  }

  async function save(silent = false): Promise<Campaign | null> {
    const body = validate();
    if (!body) return null;
    saving = true;
    try {
      const c = selected
        ? await call(api.PUT('/api/v1/campaigns/{id}', { params: { path: { id: selected.id } }, body }))
        : await call(api.POST('/api/v1/campaigns', { body }));
      upsert(c);
      selectedId = c.id;
      composing = false;
      if (!silent) toast(`Saved ${c.name}.`);
      return c;
    } catch (e) {
      if (!applyServerErrors(e)) toast(`Couldn't save the campaign. ${e instanceof Error ? e.message : ''}`, 'error');
      return null;
    } finally {
      saving = false;
    }
  }
  function upsert(c: Campaign) {
    const i = campaigns.findIndex((x) => x.id === c.id);
    if (i >= 0) campaigns[i] = c;
    else campaigns = [c, ...campaigns];
  }

  async function launch() {
    if (launching || (selected && (selected.status === 'running' || selected.status === 'done'))) return;
    launching = true;
    try {
      const saved = editable ? await save(true) : selected;
      if (!saved) return;
      const resumed = saved.status === 'paused';
      const c = await call(api.POST('/api/v1/campaigns/{id}/launch', { params: { path: { id: saved.id } } }));
      upsert(c);
      toast(resumed ? `Resumed ${c.name}. ${count(c.sending_today)} invites queued today.` : `Launched ${c.name}. ${count(c.sending_today)} invites queued today.`);
      void loadOutbox();
    } catch (e) {
      toast(e instanceof ApiError && e.status === 409 ? e.message : `Couldn't launch. ${e instanceof Error ? e.message : ''}`, 'error');
    } finally {
      launching = false;
    }
  }
  async function pause() {
    if (!selected || pausing) return;
    if (selected.status === 'paused') return launch();
    if (selected.status !== 'running') return;
    pausing = true;
    try {
      const c = await call(api.POST('/api/v1/campaigns/{id}/pause', { params: { path: { id: selected.id } } }));
      upsert(c);
      toast(`Paused ${c.name}.`, 'info');
    } catch (e) {
      toast(`Couldn't pause. ${e instanceof Error ? e.message : ''}`, 'error');
    } finally {
      pausing = false;
    }
  }

  useKeys(() => ({
    n: () => void newCampaign(),
    'mod+enter': () => void launch(),
    p: () => void pause(),
    ']': () => {
      sampleIndex += 1;
    },
    '[': () => {
      sampleIndex = Math.max(0, sampleIndex - 1);
    },
  }));

  function progress(c: Campaign): number {
    const t = c.counts.queued + c.counts.sent + c.counts.accepted + c.counts.declined;
    return t ? ((c.counts.sent + c.counts.accepted + c.counts.declined) / t) * 100 : 0;
  }
</script>

<PageHeader title="Outreach">
  {#snippet actions()}<Button variant="primary" kbd="n" onclick={newCampaign}><Icon name="plus" size={14} /> New campaign</Button>{/snippet}
</PageHeader>

{#if loading}
  <div class="flex min-h-0 flex-1" aria-busy="true">
    <div class="flex w-80 flex-col gap-2 border-r border-border p-4">{#each [0, 1, 2] as i (i)}<Skeleton class="h-20" />{/each}</div>
    <div class="flex flex-1 flex-col gap-3 p-6"><Skeleton class="h-8 w-80" /><Skeleton class="h-24" /><Skeleton class="h-40" /></div>
  </div>
{:else if error}
  <ErrorState message="Couldn't load campaigns. Retry" {error} onretry={load} />
{:else if campaigns.length === 0 && !composing}
  <EmptyState title="No campaigns yet. Pick an audience, write a message and launch your first outreach.">
    <Button variant="primary" kbd="n" onclick={newCampaign}>New campaign</Button>
  </EmptyState>
{:else}
  <div class="flex min-h-0 flex-1">
    <nav aria-label="Campaigns" class="w-80 shrink-0 overflow-y-auto border-r border-border bg-surface">
      <ul class="flex flex-col">
        {#if composing}
          <li class="border-b border-border bg-accent-subtle px-4 py-3 text-sm font-[550] text-accent-fg shadow-[inset_2px_0_0_var(--color-accent)]">New campaign</li>
        {/if}
        {#each campaigns as c (c.id)}
          {@const active = c.id === selectedId}
          <li>
            <button
              type="button"
              aria-current={active ? 'true' : undefined}
              class="flex w-full flex-col gap-1.5 border-b border-border px-4 py-3 text-left {active ? 'bg-accent-subtle shadow-[inset_2px_0_0_var(--color-accent)]' : 'hover:bg-surface-sunken'}"
              onclick={() => select(c)}
            >
              <span class="flex w-full items-center gap-2"><span class="truncate text-sm font-[550]">{c.name}</span><span class="ml-auto"><Pill tone={STATUS_TONE[c.status]}>{humanize(c.status)}</Pill></span></span>
              <span class="num flex gap-3 text-xs text-fg-muted">
                <span>{count(c.counts.sent)} sent</span><span class="text-success-fg">{count(c.counts.accepted)} accepted</span><span>{count(c.counts.declined)} declined</span>
              </span>
              <span class="h-1 w-full overflow-hidden rounded-pill bg-surface-sunken" role="progressbar" aria-label="Outbox progress" aria-valuenow={Math.round(progress(c))} aria-valuemin={0} aria-valuemax={100}>
                <span class="block h-full bg-accent" style:width="{progress(c)}%"></span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    </nav>

    <section class="min-w-0 flex-1 overflow-y-auto" aria-label="Campaign composer">
      <div class="grid grid-cols-[minmax(0,1fr)_22rem] gap-6 p-6 max-[1200px]:grid-cols-1">
        <form class="flex flex-col gap-5" onsubmit={(e) => { e.preventDefault(); void save(); }}>
          <div class="flex items-center gap-3">
            <h2 class="text-base font-semibold">{selected ? selected.name : 'New campaign'}</h2>
            {#if selected}<Pill tone={STATUS_TONE[selected.status]}>{humanize(selected.status)}</Pill>{/if}
            {#if selected?.launched_at}<span class="num text-xs text-fg-muted">launched {dateTime(selected.launched_at)}</span>{/if}
          </div>
          <div class="grid grid-cols-[1fr_16rem] gap-3">
            <Input label="Name" bind:value={name} bind:el={nameEl} maxlength={80} error={nameError} disabled={!editable} />
            <Select label="Product" bind:value={productId} disabled={locked} options={products.map((p) => ({ value: p.id, label: `${p.name} · ${bps(p.commission_bps)}` }))} />
          </div>

          <fieldset class="flex flex-col gap-2" disabled={locked}>
            <legend class="mb-1 text-xs font-[550]">Audience</legend>
            <div class="flex flex-wrap items-start gap-2">
              <MultiSelect label="Tier" bind:values={tiers} options={TIERS.map((t) => ({ value: t, label: t }))} />
              <MultiSelect label="Stage" bind:values={stages} options={STAGES.map((s) => ({ value: s, label: humanize(s) }))} />
              <MultiSelect label="Category" bind:values={categories} options={categoryOptions} />
              <div class="w-28"><Input label="Minimum ROI" hideLabel numeric unit="x" placeholder="ROI min" bind:value={roiMin} disabled={locked} /></div>
            </div>
            <p class="text-sm" aria-live="polite" data-testid="audience-count">
              {#if audienceCount === null}<span class="text-fg-muted">Counting creators...</span>
              {:else}<span class="num font-semibold transition-opacity {countPending ? 'opacity-60' : ''}">{count(audienceCount)}</span> {audienceCount === 1 ? 'creator matches' : 'creators match'}{/if}
            </p>
            {#if locked}<p class="text-xs text-fg-muted">Audience and product are locked after launch.</p>{/if}
          </fieldset>

          <div class="flex flex-col gap-1.5">
            <div class="flex items-center justify-between">
              <label for="tpl" class="text-xs font-[550]">Message template</label>
              <div class="flex items-center gap-1" role="group" aria-label="Insert variable">
                {#each VARIABLES as v (v)}
                  <button type="button" class="num h-6 rounded-sm border border-border px-1.5 text-2xs text-fg-muted hover:border-border-strong hover:text-fg disabled:opacity-45" disabled={!editable} onclick={() => insertVar(v)}>{`{{${v}}}`}</button>
                {/each}
              </div>
            </div>
            <textarea
              id="tpl"
              bind:this={templateEl}
              bind:value={template}
              rows="5"
              maxlength="2000"
              disabled={!editable}
              class="field num py-2 text-sm leading-relaxed {templateError || unknownVars.length ? 'border-danger' : ''}"
              aria-invalid={templateError || unknownVars.length ? 'true' : undefined}
              aria-describedby="tpl-help{templateError || unknownVars.length ? ' tpl-err' : ''}"
            ></textarea>
            <p id="tpl-help" class="text-xs text-fg-muted">Variables: {'{{handle}}'}, {'{{first_name}}'}, {'{{product}}'}, {'{{commission}}'}.</p>
            {#if templateError || unknownVars.length}
              <p id="tpl-err" class="text-xs text-danger-fg" role="alert">{templateError ?? `Template uses {{${unknownVars[0]}}}, which isn't a known variable.`}</p>
            {/if}
          </div>

          <div class="flex items-end gap-3">
            <div class="w-36"><Input label="Daily cap" numeric bind:value={dailyCap} error={capError} inputmode="numeric" disabled={!editable} helper="Invites per sim day" /></div>
            <div class="ml-auto flex items-center gap-2 pb-5">
              {#if editable}<Button type="submit" loading={saving}>Save draft</Button>{/if}
              {#if selected?.status === 'running'}
                <Button kbd="p" loading={pausing} onclick={pause}><Icon name="pause" size={14} /> Pause</Button>
              {:else if selected?.status === 'paused'}
                <Button variant="primary" kbd="p" loading={launching} onclick={launch}><Icon name="play" size={14} /> Resume</Button>
              {:else if selected?.status !== 'done'}
                <Button variant="primary" kbd={['⌘', '↵']} loading={launching} disabled={unknownVars.length > 0} onclick={launch}>Launch</Button>
              {/if}
            </div>
          </div>
        </form>

        <aside aria-label="Message preview" class="flex flex-col gap-2">
          <div class="flex items-center justify-between">
            <h3 class="label">Preview</h3>
            <span class="flex items-center gap-1">
              <Button size="sm" variant="ghost" onclick={() => (sampleIndex = Math.max(0, sampleIndex - 1))} aria-label="Previous sample creator"><Kbd keys="[" /></Button>
              <Button size="sm" variant="ghost" onclick={() => (sampleIndex += 1)}>Next sample <Kbd keys="]" /></Button>
            </span>
          </div>
          <div class="rounded-md border border-border bg-surface p-4" aria-live="polite" data-testid="template-preview">
            {#if previewError}<p class="text-sm text-danger-fg">Preview failed. {previewError}</p>
            {:else if !preview}<Skeleton class="h-20" />
            {:else}
              <p class="mb-2 text-xs text-fg-muted">
                {#if preview.creator}To <span class="num text-fg">@{preview.creator.handle}</span> · {preview.creator.tier} · sample <span class="num">{preview.sample_index + 1}</span> of <span class="num">{count(preview.audience_count)}</span>{:else}No creator matches this audience.{/if}
              </p>
              <p class="text-sm leading-relaxed whitespace-pre-wrap">{preview.rendered}</p>
            {/if}
          </div>
        </aside>
      </div>

      {#if selected}
        <section class="border-t border-border px-6 py-4" aria-labelledby="outbox-h">
          <div class="mb-2 flex items-center gap-3">
            <h3 id="outbox-h" class="text-sm font-semibold">Outbox</h3>
            {#if selected.status === 'running'}<span class="num text-xs text-fg-muted">{count(selected.sending_today)} sending today</span>{/if}
            <div class="ml-auto">
              <Segmented label="Outbox state" size="sm" bind:value={outboxFilter} onchange={() => loadOutbox()}
                options={[{ value: 'all', label: 'All' }, { value: 'queued', label: 'Queued' }, { value: 'sent', label: 'Sent' }, { value: 'accepted', label: 'Accepted' }, { value: 'declined', label: 'Declined' }]} />
            </div>
          </div>
          {#if outboxError}<ErrorState message="Couldn't load the outbox. Retry" error={outboxError} onretry={() => loadOutbox()} />
          {:else if outbox === null}<Skeleton class="h-24" />
          {:else if outbox.length === 0}<p class="py-4 text-sm text-fg-muted">{selected.status === 'draft' ? 'Nothing queued yet. Launch to fill the outbox.' : 'No messages in this state.'}</p>
          {:else}
            <table class="w-full text-sm" aria-label="Outbox for {selected.name}">
              <thead><tr><th scope="col" class="label h-7 border-b border-border bg-surface-sunken px-3 text-left">Creator</th><th scope="col" class="label border-b border-border bg-surface-sunken px-3 text-left">State</th><th scope="col" class="label border-b border-border bg-surface-sunken px-3 text-right">Queued</th><th scope="col" class="label border-b border-border bg-surface-sunken px-3 text-right">Sent</th><th scope="col" class="label border-b border-border bg-surface-sunken px-3 text-right">Resolved</th></tr></thead>
              <tbody>
                {#each outbox as m (m.id)}
                  <tr class="h-(--layout-row)">
                    <td class="border-b border-border px-3"><span class="num">@{m.creator.handle}</span> <span class="text-xs text-fg-muted">{m.creator.tier}</span></td>
                    <td class="border-b border-border px-3"><Pill tone={OUTBOX_TONE[m.state]}>{humanize(m.state)}</Pill></td>
                    <td class="num border-b border-border px-3 text-right text-xs text-fg-muted">{dateTime(m.queued_at)}</td>
                    <td class="num border-b border-border px-3 text-right text-xs text-fg-muted">{dateTime(m.sent_at)}</td>
                    <td class="num border-b border-border px-3 text-right text-xs text-fg-muted">{dateTime(m.resolved_at)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
            {#if outboxCursor}<div class="mt-2"><Button size="sm" variant="ghost" onclick={() => loadOutbox(true)}>Load more</Button></div>{/if}
          {/if}
        </section>
      {/if}
    </section>
  </div>
{/if}
