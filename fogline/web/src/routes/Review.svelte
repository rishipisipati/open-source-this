<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError, isAbort, type S } from '../lib/api/client';
  import { href } from '../lib/router.svelte';
  import { clock, dateTime, int, dec1, med, teamName, plural } from '../lib/format';
  import { detail, numbers, range, type Moment } from '../lib/moments';
  import { help, typing, dialogOpen, plainKey } from '../lib/stores/shortcuts.svelte';
  import Button from '../lib/components/Button.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Monogram from '../lib/components/Monogram.svelte';
  import Pill from '../lib/components/Pill.svelte';
  import StatTile from '../lib/components/StatTile.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import StateBlock from '../lib/components/StateBlock.svelte';
  import MatchTimeline from '../lib/components/MatchTimeline.svelte';
  import SnapshotPanel from '../lib/components/SnapshotPanel.svelte';

  let { id }: { id: number } = $props();

  let match = $state<S['MatchDetail'] | null>(null);
  let series = $state<S['MatchSeries'] | null>(null);
  let moments = $state<Moment[]>([]);
  let status = $state<'loading' | 'ready' | 'error' | 'missing'>('loading');

  let t = $state(0);
  let selected = $state<number | null>(null);
  let announce = $state('');

  let snap = $state<S['Snapshot'] | null>(null);
  let snapLoading = $state(false);
  let snapFailed = $state(false);

  async function load() {
    status = 'loading';
    try {
      const p = { params: { path: { id } } };
      const [m, s, mo] = await Promise.all([
        unwrap(api.GET('/api/matches/{id}', p)),
        unwrap(api.GET('/api/matches/{id}/series', p)),
        unwrap(api.GET('/api/matches/{id}/moments', p)),
      ]);
      match = m;
      series = s;
      moments = mo;
      status = 'ready';
    } catch (e) {
      status = e instanceof ApiError && e.status === 404 ? 'missing' : 'error';
    }
  }
  onMount(load);

  // Snapshot at the scrubber second: debounced 150 ms, stale requests aborted.
  let ctrl: AbortController | null = null;
  async function fetchSnap(at: number) {
    ctrl?.abort();
    const c = (ctrl = new AbortController());
    snapLoading = true;
    try {
      const s = await unwrap(api.GET('/api/matches/{id}/snapshot', { params: { path: { id }, query: { t: at } }, signal: c.signal }));
      if (ctrl !== c) return;
      snap = s;
      snapFailed = false;
    } catch (e) {
      if (isAbort(e) || ctrl !== c) return;
      snapFailed = true;
    } finally {
      if (ctrl === c) snapLoading = false;
    }
  }
  $effect(() => {
    if (status !== 'ready') return;
    const at = t;
    const timer = setTimeout(() => fetchSnap(at), 150);
    return () => clearTimeout(timer);
  });
  $effect(() => () => ctrl?.abort());

  const duration = $derived(series?.duration_s ?? match?.duration_s ?? 0);
  function scrub(v: number) {
    t = Math.max(0, Math.min(duration, Math.round(v)));
  }

  let listEl: HTMLDivElement | undefined = $state();
  async function select(i: number | null, jump: boolean) {
    selected = i;
    if (i === null) {
      announce = 'Selection cleared';
      return;
    }
    const m = moments[i];
    if (jump) t = m.start_t;
    announce = `Moment ${i + 1} of ${moments.length}, ${m.title}, ${range(m)}`;
    await tick();
    listEl?.querySelector(`#moment-${i}`)?.scrollIntoView({ block: 'nearest' });
  }
  function step(dir: 1 | -1) {
    if (moments.length === 0) return;
    const n = selected === null ? (dir === 1 ? 0 : moments.length - 1) : Math.max(0, Math.min(moments.length - 1, selected + dir));
    void select(n, false);
  }
  function neighbour(dir: 1 | -1) {
    if (moments.length === 0) return;
    const order = moments.map((m, i) => ({ m, i })).sort((a, b) => a.m.start_t - b.m.start_t);
    const hit = dir === 1 ? order.find((o) => o.m.start_t > t) : [...order].reverse().find((o) => o.m.start_t < t);
    if (hit) void select(hit.i, true);
  }

  function onKey(e: KeyboardEvent) {
    if (status !== 'ready' || typing(e) || dialogOpen() || e.defaultPrevented) return;
    const target = e.target as HTMLElement;
    const onControl = !!target?.closest?.('a, button, [role="radiogroup"], summary');
    if (e.key === '[' && plainKey(e)) {
      e.preventDefault();
      neighbour(-1);
    } else if (e.key === ']' && plainKey(e)) {
      e.preventDefault();
      neighbour(1);
    } else if (e.key === 'j' && plainKey(e)) {
      e.preventDefault();
      step(1);
    } else if (e.key === 'k' && plainKey(e)) {
      e.preventDefault();
      step(-1);
    } else if (e.key === 'Enter' && !onControl && selected !== null) {
      e.preventDefault();
      void select(selected, true);
    } else if (e.key === 'Escape' && selected !== null) {
      e.preventDefault();
      void select(null, false);
    } else if (target === document.body || target?.id === 'main') {
      // Arrow keys move the scrubber when nothing else has focus.
      const s = e.altKey ? 60 : e.shiftKey ? 10 : 1;
      if (e.key === 'ArrowRight') scrub(t + s);
      else if (e.key === 'ArrowLeft') scrub(t - s);
      else if (e.key === 'Home') scrub(0);
      else if (e.key === 'End') scrub(duration);
      else return;
      e.preventDefault();
    }
  }
  function listKey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') step(1);
    else if (e.key === 'ArrowUp') step(-1);
    else if (e.key === 'Home') void select(0, false);
    else if (e.key === 'End') void select(moments.length - 1, false);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  const valuetext = $derived.by(() => {
    const parts = [clock(t)];
    if (series) {
      const i = Math.max(0, Math.min(series.net_worth.length - 1, Math.round((t - series.start_t) / series.step_s)));
      const nw = series.net_worth[i];
      if (nw !== undefined) parts.push(`net worth ${int(nw)}`);
    }
    if (snap && Math.abs(snap.t - t) <= 2) parts.push(`${plural(snap.kills, 'kill')} ${plural(snap.deaths, 'death')}`);
    return parts.join(', ');
  });

  const lhDelta = $derived.by(() => {
    const median = match?.benchmark.lh10_median;
    if (!match || match.lh10 === null || median === null || median === undefined) return null;
    // Display-only difference between two API values for the delta chip.
    const d = match.lh10 - median;
    return { text: `${med(Math.abs(d))} vs median`, dir: d > 0 ? 'up' : d < 0 ? 'down' : 'flat', good: d >= 0 } as const;
  });

  const tone = { warn: 'bg-warn', bad: 'bg-bad', info: 'bg-info' } as const;
  const sel = $derived(selected !== null ? moments[selected] : null);
  const minutes = $derived(series ? Array.from({ length: Math.floor(series.duration_s / 60) + 1 }, (_, m) => m) : []);
  function at(arr: number[], tt: number): number | undefined {
    if (!series) return undefined;
    return arr[Math.max(0, Math.min(arr.length - 1, Math.round((tt - series.start_t) / series.step_s)))];
  }
</script>

<svelte:window onkeydown={onKey} />

<a href={href('/matches')} class="mb-4 inline-flex items-center gap-1.5 text-sm text-muted hover:text-fg">
  <Icon name="arrow-left" size={16} />Matches
</a>

{#if status === 'missing'}
  <h1 class="sr-only">Match review</h1>
  <StateBlock tone="error" title="This match isn't here. It may have been deleted.">
    {#snippet actions()}<Button variant="primary" href={href('/matches')}>Back to matches</Button>{/snippet}
  </StateBlock>
{:else if status === 'error'}
  <h1 class="sr-only">Match review</h1>
  <StateBlock tone="error" title="Couldn't load this match.">
    {#snippet actions()}
      <Button variant="primary" icon="refresh" onclick={load}>Try again</Button>
      <Button href={href('/matches')}>Back to matches</Button>
    {/snippet}
  </StateBlock>
{:else if status === 'loading' || !match || !series}
  <h1 class="sr-only">Match review</h1>
  <Skeleton label="Loading match">
    <div class="mb-6 flex items-center gap-4"><div class="skeleton size-12"></div><div class="skeleton h-8 w-64"></div></div>
    <div class="mb-6 grid grid-cols-2 gap-4 lg:grid-cols-5">
      {#each Array(5) as _, i (i)}<div class="skeleton h-28"></div>{/each}
    </div>
    <div class="grid gap-5 min-[1100px]:grid-cols-[1fr_320px]">
      <div class="flex flex-col gap-2 rounded-lg border border-line bg-surface p-4">
        <div class="skeleton h-[168px]"></div>
        <div class="skeleton h-[72px]"></div>
        <div class="skeleton h-10"></div>
        <div class="skeleton h-14"></div>
        <div class="skeleton h-11"></div>
      </div>
      <div class="skeleton h-96"></div>
    </div>
  </Skeleton>
{:else}
  <header class="mb-6 flex flex-wrap items-start justify-between gap-4">
    <div class="flex items-center gap-4">
      <Monogram hero={match.hero} size="lg" name={false} />
      <div>
        <h1 class="text-2xl font-semibold">{match.hero.display_name}</h1>
        <p class="num mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-muted">
          <Pill result={match.result} />
          <span>{clock(match.duration_s)} · {dateTime(match.started_at)} · {teamName(match.team)}</span>
          {#if match.simulated}<span class="text-muted">· Simulated</span>{/if}
          {#if match.status === 'incomplete'}<span class="text-muted">· Incomplete</span>{/if}
        </p>
      </div>
    </div>
    <Button onclick={() => (help.open = true)} iconRight="keyboard">Shortcuts</Button>
  </header>

  <div class="mb-6 grid grid-cols-2 gap-4 lg:grid-cols-5">
    <StatTile
      label="K / D / A"
      value="{match.kills} / {match.deaths} / {match.assists}"
      context={match.benchmark.kills_median !== null
        ? `Your median: ${med(match.benchmark.kills_median)} / ${med(match.benchmark.deaths_median)} / ${med(match.benchmark.assists_median)}`
        : undefined}
      noBenchmark={match.benchmark.kills_median === null}
    />
    <StatTile
      label="LH @ 10"
      value={match.lh10 === null ? '–' : String(match.lh10)}
      delta={lhDelta}
      context={match.lh10 === null
        ? 'Game ended before 10:00'
        : match.benchmark.lh10_median !== null
          ? `Your median here: ${med(match.benchmark.lh10_median)}`
          : undefined}
      noBenchmark={match.lh10 !== null && match.benchmark.lh10_median === null}
    />
    <StatTile
      label="GPM"
      value={int(match.gpm)}
      unit="gold/min"
      context={match.benchmark.gpm_median !== null ? `Median ${med(match.benchmark.gpm_median)}` : undefined}
      noBenchmark={match.benchmark.gpm_median === null}
    />
    <StatTile
      label="Net worth at 20:00"
      value={match.nw_at_20 === null ? '–' : int(match.nw_at_20)}
      context={match.nw_at_20 === null
        ? 'Game ended before 20:00'
        : match.benchmark.nw_at_20_p25 !== null && match.benchmark.nw_at_20_p75 !== null
          ? `Band ${int(match.benchmark.nw_at_20_p25)} to ${int(match.benchmark.nw_at_20_p75)}`
          : undefined}
      noBenchmark={match.nw_at_20 !== null && match.benchmark.nw_at_20_p25 === null}
    />
    <StatTile
      label="Gold lost to deaths"
      value={int(match.gold_lost_deaths)}
      context="{plural(match.deaths, 'death')}, {plural(match.buybacks, 'buyback')}"
    />
  </div>

  <div class="grid items-start gap-5 min-[1100px]:grid-cols-[minmax(0,1fr)_320px]">
    <div class="min-w-0 rounded-lg border border-line bg-surface py-4 pr-0 pl-0">
      <MatchTimeline {series} {moments} {t} {selected} {valuetext} onscrub={scrub} onpick={(i) => select(i, true)} />
      <details class="mx-4 mt-3 text-sm">
        <summary class="cursor-pointer text-muted hover:text-fg">Show data as a table</summary>
        <div class="mt-3 grid gap-4 lg:grid-cols-2">
          <div class="max-h-72 overflow-auto rounded-md border border-line">
            <table class="w-full text-left text-xs">
              <caption class="sr-only">Net worth and LH/min per minute</caption>
              <thead class="sticky top-0 bg-surface text-muted">
                <tr><th class="px-2 py-1">Time</th><th class="px-2 py-1 text-right">Net worth</th><th class="px-2 py-1 text-right">Band median</th><th class="px-2 py-1 text-right">LH/min</th></tr>
              </thead>
              <tbody>
                {#each minutes as m (m)}
                  <tr class="border-t border-line">
                    <td class="num-mono px-2 py-1">{clock(m * 60)}</td>
                    <td class="num px-2 py-1 text-right">{int(at(series.net_worth, m * 60))}</td>
                    <td class="num px-2 py-1 text-right">{int(series.benchmark.band?.nw_median[m] ?? null)}</td>
                    <td class="num px-2 py-1 text-right">{dec1(at(series.lh_per_min, m * 60))}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          <div class="flex flex-col gap-4">
            <table class="w-full text-left text-xs">
              <caption class="mb-1 text-left text-muted">Deaths</caption>
              <thead class="text-muted"><tr><th class="px-2 py-1">Time</th><th class="px-2 py-1 text-right">Gold lost</th><th class="px-2 py-1">Buyback</th></tr></thead>
              <tbody>
                {#each series.deaths as d (d.t)}
                  <tr class="border-t border-line"><td class="num-mono px-2 py-1">{clock(d.t)}</td><td class="num px-2 py-1 text-right">{int(d.gold_lost)}</td><td class="px-2 py-1">{d.buyback_t !== null ? 'Used' : 'No'}</td></tr>
                {:else}
                  <tr><td colspan="3" class="px-2 py-1 text-muted">No deaths</td></tr>
                {/each}
              </tbody>
            </table>
            <table class="w-full text-left text-xs">
              <caption class="mb-1 text-left text-muted">Items</caption>
              <thead class="text-muted"><tr><th class="px-2 py-1">Time</th><th class="px-2 py-1">Item</th><th class="px-2 py-1 text-right">Cost</th></tr></thead>
              <tbody>
                {#each series.items as it (it.name + it.t)}
                  <tr class="border-t border-line"><td class="num-mono px-2 py-1">{clock(it.t)}</td><td class="px-2 py-1">{it.display_name}</td><td class="num px-2 py-1 text-right">{int(it.cost)}</td></tr>
                {/each}
              </tbody>
            </table>
            <table class="w-full text-left text-xs">
              <caption class="mb-1 text-left text-muted">Moments</caption>
              <thead class="text-muted"><tr><th class="px-2 py-1">Span</th><th class="px-2 py-1">Moment</th></tr></thead>
              <tbody>
                {#each moments as m, i (i)}
                  <tr class="border-t border-line"><td class="num-mono px-2 py-1">{range(m)}</td><td class="px-2 py-1">{m.title}</td></tr>
                {/each}
              </tbody>
            </table>
          </div>
        </div>
      </details>
    </div>

    <div class="flex min-w-0 flex-col gap-5">
      <SnapshotPanel {snap} loading={snapLoading} failed={snapFailed} onretry={() => fetchSnap(t)} />

      <section aria-labelledby="moments-title" class="overflow-hidden rounded-lg border border-line bg-surface">
        <div class="flex items-baseline justify-between border-b border-line px-5 py-4">
          <h2 id="moments-title" class="text-base font-semibold">Moments</h2>
          <span class="num text-sm text-muted">{selected !== null ? `${selected + 1} of ${moments.length}` : `${moments.length} fired`}</span>
        </div>
        {#if moments.length === 0}
          <p class="px-5 py-6 text-sm text-muted">No moments fired in this game.</p>
        {:else}
          <div
            bind:this={listEl}
            role="listbox"
            tabindex="0"
            aria-labelledby="moments-title"
            aria-activedescendant={selected !== null ? `moment-${selected}` : undefined}
            class="max-h-[608px] overflow-y-auto focus-visible:outline-offset-[-2px]"
            onkeydown={listKey}
          >
            {#each moments as m, i (i)}
              {@const on = selected === i}
              <div
                id="moment-{i}"
                role="option"
                aria-selected={on}
                tabindex="-1"
                class="relative flex cursor-pointer gap-3 border-b border-line px-5 py-3 last:border-0 {on ? 'bg-accent-soft' : 'hover:bg-surface-2'}"
                onclick={() => select(i, true)}
                onkeydown={() => {}}
              >
                {#if on}<span class="absolute inset-y-0 left-0 w-0.5 bg-accent" aria-hidden="true"></span>{/if}
                <span class="mt-1.5 size-2.5 shrink-0 rounded-[3px] {tone[m.severity]}" aria-hidden="true"></span>
                <div class="min-w-0">
                  <p class="text-sm"><span class="font-semibold">{m.title}</span> <span class="num-mono text-muted">{range(m)}</span></p>
                  <p class="num text-sm text-muted">{detail(m)}</p>
                  <p class="mt-0.5 text-xs text-muted">{m.rule}<span class="sr-only">. {numbers(m)}</span></p>
                </div>
              </div>
            {/each}
          </div>
          {#if sel}
            <details class="border-t border-line px-5 py-3 text-sm">
              <summary class="cursor-pointer text-muted hover:text-fg">Samples for {sel.title}</summary>
              {#if sel.samples.length === 0}
                <p class="mt-2 text-xs text-muted">This rule has no per-30s samples.</p>
              {:else}
                <table class="mt-2 w-full text-xs">
                  <caption class="sr-only">Samples every 30 seconds, {sel.actual.unit}</caption>
                  <thead class="text-muted"><tr><th class="py-1 text-left">Time</th><th class="py-1 text-right">{sel.actual.unit}</th></tr></thead>
                  <tbody>
                    {#each sel.samples as s (s.t)}
                      <tr class="border-t border-line"><td class="num-mono py-1">{clock(s.t)}</td><td class="num py-1 text-right">{sel.actual.unit === 'LH/min' ? dec1(s.value) : int(s.value)}</td></tr>
                    {/each}
                  </tbody>
                </table>
              {/if}
            </details>
          {/if}
        {/if}
      </section>
    </div>
  </div>
  <p class="sr-only" aria-live="polite">{announce}</p>
{/if}
