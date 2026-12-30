<script lang="ts">
  import { onMount } from 'svelte';
  import { api, reason, unwrap } from '../lib/api/client';
  import type { Insights } from '../lib/api/types';
  import { router } from '../lib/router.svelte';
  import { bp } from '../lib/labels';
  import { date, int } from '../lib/format';
  import { span } from '../lib/stores/clock.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import TurnaroundChart from './insights/TurnaroundChart.svelte';

  type Days = '30' | '90';
  let days = $state<Days>(router.query.get('days') === '90' ? '90' : '30');
  let data = $state<Insights | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let seq = 0;

  async function load() {
    const my = ++seq;
    loading = true;
    error = null;
    try {
      const r = await unwrap(api.GET('/api/insights', { params: { query: { days: Number(days) as 30 | 90, top: 20 } } }));
      if (my === seq) data = r;
    } catch (e) {
      if (my === seq) error = reason(e);
    } finally {
      if (my === seq) loading = false;
    }
  }

  function change() {
    router.setQuery({ days: days === '30' ? null : days });
    void load();
  }

  onMount(() => void load());
</script>

<div class="min-h-0 flex-1 overflow-y-auto">
  <div class="mx-auto flex max-w-[1120px] flex-col gap-6 px-6 py-5">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <h1 class="text-xl font-semibold">Insights</h1>
      <Segmented
        label="Period"
        options={[
          { value: '30', label: '30 days' },
          { value: '90', label: '90 days' },
        ]}
        bind:value={days}
        onchange={change}
      />
    </div>

    {#if error}
      <ErrorState message="Insights didn't load." onretry={load} />
    {:else if loading && !data}
      <div class="flex flex-col gap-6" aria-busy="true">
        <div class="flex gap-12"><Skeleton width="160px" height={40} /><div class="flex w-64 flex-col gap-3"><Skeleton /><Skeleton /></div></div>
        <table class="u-table"><tbody><SkeletonRows rows={6} cols={5} /></tbody></table>
      </div>
    {:else if data && data.decided_total === 0}
      <EmptyState message="No decisions in this period. Choose 90 days or decide a case." />
    {:else if data}
      <div class="flex flex-col gap-8 transition-opacity {loading ? 'opacity-60' : ''}" aria-busy={loading ? 'true' : undefined}>
        <section aria-labelledby="lead-h" class="flex flex-wrap items-end gap-x-14 gap-y-4">
          <div>
            <h2 id="lead-h" class="text-sm text-ink-2">Met the deadline</h2>
            <p class="num text-[40px] leading-[48px] font-semibold">{data.sla.rate_bp == null ? '–' : bp(data.sla.rate_bp)}</p>
            <p class="text-xs text-ink-2">
              {#if data.sla.rate_bp == null}Too few to rate: {/if}{int(data.sla.met)} of {int(data.sla.total)} decided requests, {date(data.from)} to {date(data.to)}
            </p>
          </div>
          <dl class="grid grid-cols-[auto_auto] gap-x-6 gap-y-2 pb-1 text-sm">
            <dt class="text-ink-2">Median turnaround</dt>
            <dd class="num">{data.turnaround.median_minutes == null ? 'Too few to rate' : span(data.turnaround.median_minutes)}{#if data.turnaround.p90_minutes != null}<span class="font-sans text-ink-2">, 90th percentile {span(data.turnaround.p90_minutes)}</span>{/if}</dd>
            <dt class="text-ink-2">Ready on arrival</dt>
            <dd class="num">{bp(data.ready_on_arrival.rate_bp)} <span class="font-sans text-ink-2">({int(data.ready_on_arrival.ready)} of {int(data.ready_on_arrival.total)} received)</span></dd>
          </dl>
        </section>

        <section aria-labelledby="ovr-h" class="flex flex-col gap-2">
          <h2 id="ovr-h" class="text-base font-semibold">Override rate by criterion</h2>
          <p class="text-xs text-ink-2">How often reviewers changed the engine's result on approved or denied requests. Rates need 5 or more decisions.</p>
          {#if data.override_rates.length === 0}
            <p class="text-sm text-ink-2">No criteria were evaluated on decided requests in this period.</p>
          {:else}
            <div class="u-card overflow-hidden">
              <table class="u-table">
                <caption class="sr-only">Override rate by criterion, highest first</caption>
                <thead>
                  <tr>
                    <th scope="col">Criterion</th>
                    <th scope="col">Policy</th>
                    <th scope="col" class="r">Evaluated</th>
                    <th scope="col" class="r">Overridden</th>
                    <th scope="col" class="w-56">Rate</th>
                  </tr>
                </thead>
                <tbody>
                  {#each data.override_rates as r (`${r.policy_id}-${r.criterion_key}`)}
                    <tr>
                      <td>{r.criterion_text}</td>
                      <td class="text-ink-2">{r.policy_name}</td>
                      <td class="r num">{int(r.evaluated)}</td>
                      <td class="r num">{int(r.overridden)}</td>
                      <td>
                        {#if r.rate_bp == null}
                          <span class="text-ink-2">Too few to rate</span>
                        {:else}
                          <span class="flex items-center gap-2">
                            <span class="h-1.5 w-28 overflow-hidden rounded-full bg-surface-2" aria-hidden="true">
                              <span class="block h-full rounded-full bg-accent" style="width: {Math.max(2, r.rate_bp / 100)}%"></span>
                            </span>
                            <span class="num">{bp(r.rate_bp)}</span>
                          </span>
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        </section>

        <section class="flex flex-col">
          <TurnaroundChart series={data.turnaround.series} />
        </section>
      </div>
    {/if}
  </div>
</div>
