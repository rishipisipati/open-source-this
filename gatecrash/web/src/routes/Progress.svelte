<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap } from '../lib/api/client';
  import type { BankList, BankProgress, Ride } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router, link } from '../lib/router.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import Table from '../lib/components/Table.svelte';
  import Select from '../lib/components/Select.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import StatTile from '../lib/game/StatTile.svelte';
  import ThetaTraceChart from '../lib/game/ThetaTraceChart.svelte';
  import { date, dateTime, int, percent } from '../lib/format';

  const banks = new Resource<BankList>(() => unwrap(api.GET('/api/banks')));
  let bankId = $state('');
  const prog = new Resource<BankProgress>(() => unwrap(api.GET('/api/banks/{bank_id}/progress', { params: { path: { bank_id: Number(bankId) } } })));

  onMount(() => {
    void banks.load().then(() => {
      const list = banks.data?.items ?? [];
      const q = router.query.get('bank');
      const pick = list.find((b) => String(b.id) === q) ?? list.find((b) => b.id === banks.data?.last_ride?.bank_id) ?? list[0];
      if (pick) bankId = String(pick.id);
    });
  });
  $effect(() => {
    if (bankId) {
      router.setQuery({ bank: bankId });
      void prog.load();
    }
  });

  const options = $derived((banks.data?.items ?? []).map((b) => ({ value: String(b.id), label: b.name })));
  let sort = $state<Sort>({ key: 'started_at', dir: 'descending' });
  const columns: Column<Ride>[] = [
    { key: 'started_at', label: 'Date', sortable: true },
    { key: 'score', label: 'Score', sortable: true, align: 'right' },
    { key: 'gates', label: 'Gates', sortable: true, align: 'right' },
    { key: 'accuracy', label: 'Accuracy', sortable: true, align: 'right' },
    { key: 'rating', label: 'Rating', sortable: true, align: 'right' },
  ];
  const p = $derived(prog.data);

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if ((e.key === '[' || e.key === ']') && options.length) {
      const i = options.findIndex((o) => o.value === bankId);
      const j = (i + (e.key === ']' ? 1 : -1) + options.length) % options.length;
      bankId = options[j]?.value ?? bankId;
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-6xl flex-col gap-5 px-6 py-6">
  <div class="flex flex-wrap items-end justify-between gap-3">
    <div>
      <h1 class="font-display text-2xl font-semibold">Progress</h1>
      <p class="mt-1 text-ink-2">How your rating moves, ride by ride.</p>
    </div>
    {#if options.length}<Select label="Bank ([ and ] to switch)" {options} bind:value={bankId} />{/if}
  </div>

  {#if banks.error || prog.error}
    <ErrorState message="Couldn't load your progress. {banks.error ?? prog.error}" onretry={() => (banks.error ? banks.load() : prog.load())} />
  {:else if banks.data && options.length === 0}
    <div class="u-card">
      <EmptyState message="No rides yet. Ride a bank to start your rating line.">
        {#snippet action()}<a href="/" onclick={link} class="u-btn u-btn-primary h-8 px-3">Go to Garage</a>{/snippet}
      </EmptyState>
    </div>
  {:else if !p || (prog.loading && String(p.bank_id) !== bankId)}
    <div class="flex flex-col gap-4" aria-busy="true">
      <div class="grid grid-cols-3 gap-3">{#each [1, 2, 3] as k (k)}<div class="u-card p-4"><Skeleton width="60%" /></div>{/each}</div>
      <div class="u-card p-4"><Skeleton height={180} /></div>
    </div>
  {:else if p.rides.length === 0}
    <div class="u-card">
      <EmptyState message="No rides yet. Ride a bank to start your rating line.">
        {#snippet action()}<a href="/" onclick={link} class="u-btn u-btn-primary h-8 px-3">Go to Garage</a>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
      <StatTile label="Current rating" value={p.current_rating == null ? 'n/a' : String(p.current_rating)} sub={p.current_rating_pm == null ? undefined : `± ${p.current_rating_pm}`} />
      <StatTile label="Best score" value={int(p.best_score)} />
      <StatTile label="Rides" value={int(p.ride_count)} />
    </div>
    <section class="u-card p-4" aria-labelledby="pchart-h">
      <h2 id="pchart-h" class="mb-2 text-sm font-semibold">Rating after each ride</h2>
      <ThetaTraceChart title="Rating by ride on {p.bank_name}" xTitle="Ride" height={200} points={p.rides.map((r) => ({ label: date(r.started_at).replace(/, \d{4}$/, ''), rating: r.rating, lo: Math.max(200, r.rating - r.rating_pm), hi: Math.min(1800, r.rating + r.rating_pm) }))} />
    </section>
    <div class="u-card overflow-x-auto">
      <Table caption="Rides on {p.bank_name}" {columns} rows={p.rides} key={(r) => r.id} bind:sort onrowclick={(r) => router.go(`/rides/${r.id}`)}>
        {#snippet row(r)}
          <td><a href="/rides/{r.id}" onclick={link} tabindex="-1" class="hover:underline">{dateTime(r.started_at)}</a></td>
          <td class="r num">{int(r.score)}</td>
          <td class="r num">{r.gates}</td>
          <td class="r num">{percent(r.accuracy)}</td>
          <td class="r num">{r.rating} <span class="text-ink-2">± {r.rating_pm}</span></td>
        {/snippet}
      </Table>
    </div>
  {/if}
</div>
