<script lang="ts">
  import { untrack } from 'svelte';
  import { api, call, type Overview, type Schemas } from '../api/client';
  import Button from '../components/Button.svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import KpiTile from '../components/KpiTile.svelte';
  import GmvChart from '../components/GmvChart.svelte';
  import Skeleton from '../components/Skeleton.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import ErrorState from '../components/ErrorState.svelte';
  import Segmented from '../components/Segmented.svelte';
  import Table, { type Column } from '../components/Table.svelte';
  import { useKeys } from '../stores/keys.svelte';
  import { openCreator } from '../stores/ui.svelte';
  import { advanceSimulator } from '../sim';
  import { bps, count, money, humanize } from '../format';

  type RoiRow = Schemas['CreatorRoiRow'];
  let data = $state<Overview | null>(null);
  let error = $state<unknown>(null);
  let loading = $state(true);
  let days = $state<30 | 90>(30);
  let advancing = $state(false);

  async function load() {
    loading = data === null;
    error = null;
    try {
      data = await call(api.GET('/api/v1/overview', { params: { query: { days } } }));
    } catch (e) {
      error = e;
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    void days;
    untrack(load);
  });

  async function advance() {
    if (advancing) return;
    advancing = true;
    if (await advanceSimulator(1)) await load();
    advancing = false;
  }

  useKeys(() => ({
    s: () => void advance(),
    t: () => {
      days = days === 30 ? 90 : 30;
    },
  }));

  const empty = $derived(
    data !== null &&
      data.funnel.every((f) => f.count === 0) &&
      data.gmv_by_day.every((d) => d.gmv_cents === 0) &&
      data.pending_requests === 0,
  );
  const funnelMax = $derived(Math.max(1, ...(data?.funnel.map((f) => f.count) ?? [1])));

  function sentence(label: string, value: string, delta: number | null): string {
    if (delta === null) return `${label}, ${value}, no prior period`;
    const dir = delta > 0 ? 'up' : delta < 0 ? 'down' : 'flat';
    return `${label}, ${value}, ${dir} ${bps(Math.abs(delta), 'pct').replace('%', ' percent')}`;
  }
  const roiCols: Column[] = [
    { key: 'creator', label: 'Creator' },
    { key: 'cost', label: 'Cost', align: 'right' },
    { key: 'gmv', label: 'Attributed GMV', align: 'right' },
    { key: 'roi', label: 'ROI', align: 'right' },
  ];
</script>

<PageHeader title="Overview" sub={data ? `Simulator day ${data.sim_day}` : undefined}>
  {#snippet actions()}
    <Button variant="primary" kbd="s" loading={advancing} onclick={advance}>Advance simulator 1 day</Button>
  {/snippet}
</PageHeader>

<div class="min-h-0 flex-1 overflow-y-auto px-6 py-5" aria-busy={loading}>
  {#if loading}
    <div class="grid grid-cols-4 gap-3">{#each [0, 1, 2, 3] as i (i)}<Skeleton class="h-[104px]" />{/each}</div>
    <div class="mt-4 grid grid-cols-[2fr_3fr] gap-4"><Skeleton class="h-72" /><Skeleton class="h-72" /></div>
    <div class="mt-4 grid grid-cols-2 gap-4"><Skeleton class="h-56" /><Skeleton class="h-56" /></div>
  {:else if error}
    <ErrorState message="Couldn't load the overview. Retry" {error} onretry={load} />
  {:else if data && empty}
    <EmptyState title="No activity yet. Advance the simulator to generate requests, videos and orders.">
      <Button variant="primary" kbd="s" loading={advancing} onclick={advance}>Advance simulator 1 day</Button>
    </EmptyState>
  {:else if data}
    {@const k = data.kpis}
    {#if data.pending_requests > 0}
      <a href="#/requests" class="mb-4 flex h-10 items-center gap-3 rounded-md border border-warn/40 bg-warn-subtle px-4 text-sm text-warn-fg hover:border-warn">
        <span class="size-1.5 rounded-full bg-warn" aria-hidden="true"></span>
        <span><span class="num font-semibold">{count(data.pending_requests)}</span> requests waiting. <span class="underline underline-offset-2">Triage them</span></span>
        <span class="ml-auto"><kbd>g</kbd> <kbd>r</kbd></span>
      </a>
    {/if}
    <section aria-label="Key metrics" class="grid grid-cols-4 gap-3 max-[1100px]:grid-cols-2">
      <KpiTile label="GMV 30d" value={money(k.gmv_30d_cents.value)} deltaBps={k.gmv_30d_cents.delta_bps} sparkline={k.gmv_30d_cents.sparkline} href="#/creators"
        sentence={sentence('GMV last 30 days', money(k.gmv_30d_cents.value), k.gmv_30d_cents.delta_bps)} />
      <KpiTile label="Sample spend 30d" value={money(k.sample_spend_30d_cents.value)} deltaBps={k.sample_spend_30d_cents.delta_bps} goodWhenUp={false}
        sparkline={k.sample_spend_30d_cents.sparkline} href="#/requests"
        sentence={sentence('Sample spend last 30 days', money(k.sample_spend_30d_cents.value), k.sample_spend_30d_cents.delta_bps)} />
      <KpiTile label="ROI" value={bps(k.roi_bps.value, 'roi')} deltaBps={k.roi_bps.delta_bps} sparkline={k.roi_bps.sparkline} href="#/rules"
        sentence={sentence('Return on sample spend', bps(k.roi_bps.value, 'roi'), k.roi_bps.delta_bps)} />
      <KpiTile label="Posted rate" value={bps(k.posted_rate_bps.value)} deltaBps={k.posted_rate_bps.delta_bps} sparkline={k.posted_rate_bps.sparkline} href="#/creators"
        sentence={sentence('Posted rate', bps(k.posted_rate_bps.value), k.posted_rate_bps.delta_bps)} />
    </section>

    <div class="mt-4 grid grid-cols-[2fr_3fr] gap-4 max-[1100px]:grid-cols-1">
      <section aria-labelledby="funnel-h" class="rounded-md border border-border bg-surface p-4">
        <h2 id="funnel-h" class="mb-3 text-sm font-semibold">Funnel by stage</h2>
        <ol class="flex flex-col gap-1.5">
          {#each data.funnel as f (f.stage)}
            <li class="grid grid-cols-[8.5rem_1fr_3.5rem_3rem] items-center gap-2 text-sm">
              <span class="truncate text-fg-muted">{humanize(f.stage)}</span>
              <span class="h-3.5 rounded-xs bg-surface-sunken" aria-hidden="true">
                <span class="block h-full rounded-xs bg-chart-1" style:width="{(f.count / funnelMax) * 100}%"></span>
              </span>
              <span class="num text-right">{count(f.count)}</span>
              <span class="num text-right text-xs text-fg-muted">{f.conversion_bps === null ? '' : bps(f.conversion_bps)}</span>
            </li>
          {/each}
        </ol>
      </section>
      <section aria-labelledby="gmv-h" class="rounded-md border border-border bg-surface p-4">
        <div class="mb-2 flex items-center gap-3">
          <h2 id="gmv-h" class="text-sm font-semibold">GMV by day</h2>
          <span class="flex items-center gap-1.5 text-xs text-fg-muted"><span class="h-0.5 w-3 bg-chart-1" aria-hidden="true"></span>GMV</span>
          <span class="flex items-center gap-1.5 text-xs text-fg-muted"><span class="w-3 border-t border-dashed border-fg-muted" aria-hidden="true"></span>Sample spend</span>
          <div class="ml-auto flex items-center gap-2">
            <Segmented label="Chart range" size="sm" bind:value={days} options={[{ value: 30, label: '30d' }, { value: 90, label: '90d' }]} />
            <kbd>t</kbd>
          </div>
        </div>
        <GmvChart points={data.gmv_by_day} />
      </section>
    </div>

    <div class="mt-4 grid grid-cols-2 gap-4 max-[1100px]:grid-cols-1">
      {#each [{ title: 'Top 5 creators by ROI', rows: data.top_creators }, { title: 'Bottom 5 creators by ROI', rows: data.bottom_creators }] as t (t.title)}
        <section class="overflow-hidden rounded-md border border-border bg-surface" aria-label={t.title}>
          <h2 class="px-4 py-3 text-sm font-semibold">{t.title}</h2>
          {#if t.rows.length === 0}
            <p class="px-4 pb-4 text-sm text-fg-muted">No creators with shipped samples yet.</p>
          {:else}
            <Table label={t.title} columns={roiCols} rows={t.rows} rowKey={(r: RoiRow) => r.creator.id} sticky={false}
              onrowclick={(r: RoiRow) => openCreator(r.creator.id, t.rows.map((x) => x.creator.id))}>
              {#snippet cell(r: RoiRow, c: Column)}
                {#if c.key === 'creator'}
                  <button type="button" class="num text-left hover:underline" onclick={(e) => { e.stopPropagation(); openCreator(r.creator.id, t.rows.map((x) => x.creator.id)); }}>@{r.creator.handle}</button>
                  <span class="ml-1 text-xs text-fg-muted">{r.creator.tier}</span>
                {:else if c.key === 'cost'}{money(r.cost_cents)}
                {:else if c.key === 'gmv'}{money(r.attributed_gmv_cents)}
                {:else}<span class={r.roi_bps !== null && r.roi_bps < 10000 ? 'text-danger-fg' : 'text-success-fg'}>{bps(r.roi_bps, 'roi')}</span>
                {/if}
              {/snippet}
            </Table>
          {/if}
        </section>
      {/each}
    </div>
  {/if}
</div>
