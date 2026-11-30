<script lang="ts">
  import { MEDAL_NAME, runTime } from '../lib/game/speedrun';
  import { api, unwrap } from '../lib/api/client';
  import type { GateResult, RideSummary } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router, link } from '../lib/router.svelte';
  import { routeParam } from '.';
  import { isTyping } from '../lib/components/rowNav';
  import Table from '../lib/components/Table.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import StatTile from '../lib/game/StatTile.svelte';
  import LaneChip from '../lib/game/LaneChip.svelte';
  import ThetaTraceChart from '../lib/game/ThetaTraceChart.svelte';
  import AboutScoring from '../lib/game/AboutScoring.svelte';
  import { savedPips } from '../lib/game/lanes';
  import { dateTime, int, percent, decimal } from '../lib/format';

  const id = $derived(routeParam(router.path, 'id'));
  const res = new Resource<RideSummary>(() => unwrap(api.GET('/api/rides/{ride_id}', { params: { path: { ride_id: id ?? 0 } } })));
  $effect(() => {
    if (id != null) void res.load();
  });

  const data = $derived(res.data);
  let sort = $state<Sort>({ key: 'seq', dir: 'ascending' });
  let open = $state<number | null>(null);
  const columns: Column<GateResult>[] = [
    { key: 'seq', label: 'Gate', sortable: true, align: 'right' },
    { key: 'stem', label: 'Question' },
    { key: 'lane', label: 'Your answer' },
    { key: 'correct_lane', label: 'Correct answer' },
    { key: 'correct', label: 'Outcome', sortable: true },
    { key: 'commit', label: 'Mode', sortable: true },
    { key: 'response_ms', label: 'Time', sortable: true, align: 'right' },
  ];

  function again() {
    if (data) router.go(data.ride.mode === 'speedrun' ? `/ride/${data.ride.bank_id}?mode=speedrun&seed=${data.ride.course?.seed ?? 1}` : `/ride/${data.ride.bank_id}?pips=${savedPips()}`);
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if ((e.key === 'r' || e.key === 'R') && data) {
      e.preventDefault();
      again();
    } else if ((e.key === 'j' || e.key === 'k') && data) {
      const rows = Array.from(document.querySelectorAll<HTMLElement>('tbody tr[data-row]'));
      const i = rows.indexOf(document.activeElement as HTMLElement);
      const t = rows[Math.max(0, Math.min(rows.length - 1, i + (e.key === 'j' ? 1 : -1)))];
      if (t) {
        rows.forEach((r) => (r.tabIndex = -1));
        t.tabIndex = 0;
        t.focus();
      }
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-6xl flex-col gap-5 px-6 py-6">
  <div class="flex flex-wrap items-end justify-between gap-3">
    <div>
      <h1 class="font-display text-2xl font-semibold">Ride results</h1>
      {#if data}<p class="mt-1 text-ink-2">{data.ride.bank_name} · {dateTime(data.ride.started_at)}{data.ride.status === 'active' ? ' · still riding' : ''}{data.ride.mode === 'speedrun' ? ' · Speedrun' : ''}</p>{#if data.ride.end_reason === 'finished'}<span class="mt-1 inline-block rounded-pill bg-medal-gold px-3 py-0.5 text-sm font-semibold text-[var(--medal-gold-ink)]">Bank cleared</span>{/if}{/if}
    </div>
    {#if data}<button type="button" class="u-btn u-btn-primary h-8 px-3" onclick={again}>Ride again <Kbd>R</Kbd></button>{/if}
  </div>

  {#if id == null}
    <ErrorState message="Couldn't load this ride. The link looks wrong." />
  {:else if res.loading && !data}
    <div class="flex flex-col gap-4" aria-busy="true">
      <div class="grid grid-cols-2 gap-3 md:grid-cols-4">
        {#each [1, 2, 3, 4] as k (k)}<div class="u-card p-4"><Skeleton width="50%" /><div class="mt-2"><Skeleton width="70%" height={20} /></div></div>{/each}
      </div>
      <div class="u-card h-56 p-4"><Skeleton height={180} /></div>
      <div class="u-card"><SkeletonRows rows={5} cols={6} /></div>
    </div>
  {:else if res.error}
    <ErrorState message="Couldn't load this ride. {res.error}" onretry={() => res.load()} />
  {:else if data && data.gates.length === 0}
    <div class="u-card">
      <EmptyState message="No gates this time. End a ride after at least one gate to see results.">
        {#snippet action()}<button type="button" class="u-btn u-btn-primary h-8 px-3" onclick={again}>Ride again</button>{/snippet}
      </EmptyState>
    </div>
  {:else if data}
    <div class="grid grid-cols-2 gap-3 md:grid-cols-4">
      <StatTile label="Rating" value={String(data.ride.rating)} sub="± {data.ride.rating_pm}" />
      {#if data.ride.mode === 'speedrun'}
        <StatTile label="Official time" value={runTime(data.ride.official_ms)} sub={data.run.medal ? `${MEDAL_NAME[data.run.medal]} medal` : data.ride.end_reason === 'finished' ? 'No medal yet' : 'Run not finished'} />
      {:else}
        <StatTile label="Score" value={int(data.ride.score)} sub={data.ride.end_reason === 'finished' ? 'Bank cleared' : data.ride.end_reason === 'health' ? 'Out of health' : data.ride.end_reason === 'quit' ? 'Ended by you' : undefined} />
      {/if}
      <StatTile label="Gates passed" value={String(data.ride.gates)} sub="{data.ride.correct_count} correct · {percent(data.ride.accuracy)}" />
      <StatTile label="Best streak" value={String(data.ride.best_streak)} />
    </div>

    <div class="grid gap-4 lg:grid-cols-[2fr_1fr]">
      <section class="u-card p-4" aria-labelledby="trace-h">
        <h2 id="trace-h" class="mb-2 text-sm font-semibold">Your rating, gate by gate</h2>
        <ThetaTraceChart title="Rating by gate" points={data.trace.map((p) => ({ label: String(p.n), rating: p.rating, lo: p.lo, hi: p.hi, correct: p.correct }))} />
      </section>
      <section class="u-card p-4" aria-labelledby="topics-h">
        <h2 id="topics-h" class="mb-3 text-sm font-semibold">Accuracy by topic</h2>
        <ul class="flex flex-col gap-3">
          {#each data.topics as t (t.topic ?? '')}
            <li>
              <div class="flex justify-between text-sm"><span class="font-medium">{t.topic ?? 'No topic'}</span><span class="text-ink-2">{percent(t.accuracy)} · {t.correct}/{t.n}</span></div>
              <div class="mt-1 h-2 rounded-pill bg-surface-3" aria-hidden="true"><div class="h-full rounded-pill bg-chart-1" style="width:{t.accuracy * 100}%"></div></div>
            </li>
          {/each}
        </ul>
      </section>
    </div>

    <section class="u-card overflow-x-auto" aria-labelledby="gates-h">
      <h2 id="gates-h" class="px-4 pt-3 pb-2 text-sm font-semibold">Gate by gate <span class="font-normal text-ink-2">(<Kbd>J</Kbd>/<Kbd>K</Kbd> to move, <Kbd>Enter</Kbd> for the explanation)</span></h2>
      <Table caption="Gate by gate" {columns} rows={data.gates} key={(g) => g.presentation_id} bind:sort onrowclick={(g) => (open = open === g.presentation_id ? null : g.presentation_id)} selected={open}>
        {#snippet row(g)}
          <td class="r num" class:missed={!g.correct}>{g.seq}</td>
          <td class="max-w-[340px]">
            <div class={open === g.presentation_id ? 'py-2' : 'truncate'}>{g.stem}</div>
            {#if open === g.presentation_id}<div class="pb-2 text-ink-2">{g.explanation ?? 'No explanation for this one.'}</div>{/if}
          </td>
          <td class="max-w-[180px]"><LaneChip lane={g.lane} text={g.options[g.lane] ?? ''} /></td>
          <td class="max-w-[180px]"><LaneChip lane={g.correct_lane} text={g.options[g.correct_lane] ?? ''} /></td>
          <td>{#if g.correct}<Badge tone="ok">Correct</Badge>{:else}<Badge tone="danger">Missed</Badge>{/if}</td>
          <td>{#if g.commit === 'boost'}<Badge tone="accent">Committed</Badge>{:else}<Badge>Timed out</Badge>{/if}</td>
          <td class="r num">{decimal(g.response_ms / 1000, 1)} s</td>
        {/snippet}
      </Table>
    </section>
    <AboutScoring />
    <p class="text-sm"><a href="/progress?bank={data.ride.bank_id}" onclick={link} class="font-medium text-accent-ink underline-offset-2 hover:underline">See your progress on this bank</a></p>
  {/if}
</div>

<style>
  .missed { box-shadow: inset 3px 0 0 var(--u-danger); }
</style>
