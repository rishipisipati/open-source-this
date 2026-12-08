<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, type S } from '../lib/api/client';
  import { clock, med, dec1, int } from '../lib/format';
  import { typing, dialogOpen, plainKey } from '../lib/stores/shortcuts.svelte';
  import Button from '../lib/components/Button.svelte';
  import Select from '../lib/components/Select.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import StateBlock from '../lib/components/StateBlock.svelte';
  import Table from '../lib/components/Table.svelte';
  import TrendChart from '../lib/components/TrendChart.svelte';
  import Sparkline from '../lib/components/Sparkline.svelte';
  import Monogram from '../lib/components/Monogram.svelte';

  let heroes = $state<S['HeroCount'][]>([]);
  let heroId = $state('');
  let last = $state('20');
  let trends = $state<S['Trends'] | null>(null);
  let bench = $state<S['BenchmarkTable'] | null>(null);
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let heroEl: HTMLSelectElement | null = $state(null);
  let rangeEl: HTMLSelectElement | null = $state(null);

  onMount(() => {
    api.GET('/api/heroes').then((r) => (heroes = r.data ?? [])).catch(() => {});
  });

  let ctrl: AbortController | null = null;
  async function load() {
    ctrl?.abort();
    const c = (ctrl = new AbortController());
    status = trends ? 'ready' : 'loading';
    try {
      const query = { hero_id: heroId === '' ? undefined : Number(heroId), last: Number(last) as 10 | 20 | 30 };
      const [t, b] = await Promise.all([
        unwrap(api.GET('/api/trends', { params: { query }, signal: c.signal })),
        unwrap(api.GET('/api/benchmarks', { signal: c.signal })),
      ]);
      trends = t;
      bench = b;
      status = 'ready';
    } catch (e) {
      if (e instanceof DOMException && e.name === 'AbortError') return;
      status = 'error';
    }
  }
  $effect(() => {
    void heroId;
    void last;
    void load();
  });

  function onKey(e: KeyboardEvent) {
    if (typing(e) || !plainKey(e) || dialogOpen()) return;
    if (e.key === 'h') {
      e.preventDefault();
      heroEl?.focus();
    } else if (e.key === 'n') {
      e.preventDefault();
      rangeEl?.focus();
    }
  }

  const heroName = $derived(heroes.find((h) => String(h.id) === heroId)?.display_name ?? null);
  const emptyBody = $derived.by(() => {
    if (!trends) return '';
    if (heroName) return `Trends need at least ${trends.required} matches on a hero. You have ${trends.games} on ${heroName}.`;
    return `Trends need at least ${trends.required} matches. You have ${trends.games}.`;
  });
  const pts = $derived(trends?.points ?? []);
  const heroOptions = $derived([{ value: '', label: 'All heroes' }, ...heroes.map((h) => ({ value: String(h.id), label: h.display_name }))]);

  function trendText(s: number | null): { text: string; cls: string } {
    if (s === null) return { text: 'Not enough games yet', cls: 'text-muted' };
    if (s === 0) return { text: 'No change', cls: 'text-muted' };
    const mins = dec1(Math.abs(s) / 60);
    return s < 0 ? { text: `▼ ${mins} min earlier`, cls: 'text-good' } : { text: `▲ ${mins} min later`, cls: 'text-bad' };
  }
</script>

<svelte:window onkeydown={onKey} />

<header class="mb-5 flex flex-wrap items-end justify-between gap-3">
  <div>
    <h1 class="text-2xl font-semibold">Trends</h1>
    <p class="text-muted">How you're doing against your own past games.</p>
  </div>
  <div class="flex flex-wrap gap-3">
    <Select id="trend-hero" label="Hero" hideLabel options={heroOptions} bind:value={heroId} bind:el={heroEl} class="w-48" />
    <Select
      id="trend-range"
      label="Range"
      hideLabel
      options={[
        { value: '10', label: 'Last 10 matches' },
        { value: '20', label: 'Last 20 matches' },
        { value: '30', label: 'Last 30 matches' },
      ]}
      bind:value={last}
      bind:el={rangeEl}
      class="w-44"
    />
  </div>
</header>

{#snippet benchTable()}
  {@const b = bench}
  {#if b}
    <section aria-labelledby="bench-title" class="mt-5">
      <h2 id="bench-title" class="mb-3 text-lg font-semibold">Your benchmarks</h2>
      <Table label="Your benchmarks">
        {#snippet head()}
          <tr>
            <th scope="col">Hero</th>
            <th scope="col" class="text-right">Games</th>
            <th scope="col" class="text-right">LH@10</th>
            <th scope="col" class="text-right">GPM</th>
            <th scope="col" class="text-right">Deaths</th>
            <th scope="col" class="text-right">Deaths by phase</th>
          </tr>
        {/snippet}
        {#snippet body()}
          {#each [b.overall, ...b.heroes] as row, i (row.hero?.id ?? `all-${i}`)}
            <tr>
              <td>{#if row.hero}<Monogram hero={row.hero} size="sm" />{:else}<span class="font-medium">All heroes</span>{/if}</td>
              <td class="num text-right">{int(row.games)}</td>
              {#if row.enough}
                <td class="num text-right">{med(row.lh10_median)}</td>
                <td class="num text-right">{med(row.gpm_median)}</td>
                <td class="num text-right">{med(row.deaths_median)}</td>
                <td class="num text-right text-muted">
                  {#if row.deaths_by_phase}{med(row.deaths_by_phase.laning)} / {med(row.deaths_by_phase.mid)} / {med(row.deaths_by_phase.late)}{:else}–{/if}
                </td>
              {:else}
                <td colspan="4" class="text-right text-muted">Not enough games yet</td>
              {/if}
            </tr>
          {/each}
        {/snippet}
      </Table>
      <p class="mt-2 text-xs text-muted">Medians of complete matches. Deaths by phase: laning to 9:59, mid to 24:59, late after.</p>
    </section>
  {/if}
{/snippet}

{#if status === 'error'}
  <StateBlock tone="error" title="Couldn't load your trends.">
    {#snippet actions()}<Button variant="primary" icon="refresh" onclick={load}>Try again</Button>{/snippet}
  </StateBlock>
{:else if status === 'loading' || !trends}
  <Skeleton label="Loading trends">
    <div class="grid gap-4 lg:grid-cols-3">
      {#each Array(3) as _, i (i)}<div class="skeleton h-60"></div>{/each}
    </div>
    <div class="skeleton mt-5 h-56"></div>
    <div class="skeleton mt-5 h-48"></div>
  </Skeleton>
{:else if !trends.enough}
  <StateBlock title="Not enough games yet" body={emptyBody} />
  {@render benchTable()}
{:else}
  <div class="grid gap-4 lg:grid-cols-3">
    <TrendChart id="lh10" title="LH@10" points={pts.map((p) => ({ ...p, value: p.lh10 }))} median={trends.medians.lh10} color="var(--chart-1)" />
    <TrendChart id="gpm" title="GPM" points={pts.map((p) => ({ ...p, value: p.gpm }))} median={trends.medians.gpm} color="var(--chart-3)" />
    <TrendChart id="deaths" title="Deaths per game" points={pts.map((p) => ({ ...p, value: p.deaths }))} median={trends.medians.deaths} color="var(--chart-4)" />
  </div>

  <section aria-labelledby="items-title" class="mt-5">
    <h2 id="items-title" class="mb-3 text-lg font-semibold">Item timings</h2>
    {#if trends.items.length === 0}
      <p class="rounded-lg border border-line bg-surface px-4 py-6 text-sm text-muted">No item bought in 3 or more of these games yet.</p>
    {:else}
      <Table label="Item timings">
        {#snippet head()}
          <tr>
            <th scope="col">Item</th>
            <th scope="col" class="text-right">Your median</th>
            <th scope="col">Last 5 games</th>
            <th scope="col" class="text-right">Trend</th>
          </tr>
        {/snippet}
        {#snippet body()}
          {#each trends!.items as it (it.name)}
            {@const tr = trendText(it.trend_s)}
            <tr>
              <td>{it.display_name} <span class="text-xs text-muted">({it.games} games)</span></td>
              <td class="num-mono text-right">{clock(it.median_t)}</td>
              <td>
                <span class="sr-only">{it.last5.map((x) => clock(x.t)).join(', ')}</span>
                <Sparkline values={it.last5.map((x) => x.t)} />
              </td>
              <td class="num text-right {tr.cls}">{tr.text}</td>
            </tr>
          {/each}
        {/snippet}
      </Table>
    {/if}
  </section>

  {@render benchTable()}
{/if}
