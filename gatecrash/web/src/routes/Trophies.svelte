<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap } from '../lib/api/client';
  import type { Trophies } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { link, router } from '../lib/router.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Medal from '../lib/game/Medal.svelte';
  import FluencyBar from '../lib/game/FluencyBar.svelte';
  import RunTimesChart from '../lib/game/RunTimesChart.svelte';
  import { MEDALS, MEDAL_NAME, TITLE, gapText, shortTime } from '../lib/game/speedrun';

  // Trophy room: medals, PBs, next-medal targets, run-time history and fluency per bank (all from GET /api/trophies).
  const res = new Resource<Trophies>(() => unwrap(api.GET('/api/trophies')));
  let current = $state(-1);
  let sections: HTMLElement[] = $state([]);
  onMount(() => void res.load());

  const banks = $derived(res.data?.banks ?? []);
  const anyRuns = $derived(banks.some((b) => b.courses.some((c) => c.record)));
  const totalMedals = $derived(res.data ? MEDALS.reduce((n, m) => n + (res.data?.medals[m] ?? 0), 0) : 0);

  function go(i: number) {
    if (!banks.length) return;
    current = (i + banks.length) % banks.length;
    sections[current]?.focus();
    sections[current]?.scrollIntoView({ block: 'start', behavior: 'smooth' });
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e)) return;
    if (e.key === '[') go(current < 0 ? banks.length - 1 : current - 1);
    else if (e.key === ']') go(current + 1);
    else if (e.key === 'Enter' && (e.target as HTMLElement).closest('[data-trophy-bank]')) {
      const b = banks[current];
      if (b) router.go(`/banks/${b.bank_id}`);
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-5xl flex-col gap-5 px-6 py-6">
  <div class="flex flex-wrap items-end justify-between gap-3">
    <div>
      <h1 class="font-display text-2xl font-semibold">Trophy room</h1>
      <p class="mt-1 text-ink-2">Speed and mastery per bank. <Kbd>[</Kbd> <Kbd>]</Kbd> previous / next bank, <Kbd>Enter</Kbd> open it.</p>
    </div>
    {#if res.data && totalMedals > 0}
      <ul class="flex flex-wrap items-center gap-3" aria-label="Medals won">
        {#each MEDALS as m (m)}
          {#if res.data.medals[m] > 0}<li class="flex items-center gap-1 text-sm"><Medal medal={m} size={24} label={false} /> {res.data.medals[m]} {MEDAL_NAME[m]}</li>{/if}
        {/each}
      </ul>
    {/if}
  </div>

  {#if res.loading && !res.data}
    <div class="flex flex-col gap-4" aria-busy="true">
      {#each [1, 2] as k (k)}<div class="u-card flex flex-col gap-3 p-5"><Skeleton width="40%" height={18} /><Skeleton width="70%" /><Skeleton width="100%" height={140} /></div>{/each}
    </div>
  {:else if res.error}
    <ErrorState message="Couldn't load your trophies. Check your connection and try again." onretry={() => res.load()} />
  {:else if !anyRuns && banks.length === 0}
    <div class="u-card">
      <EmptyState message="No trophies yet. Finish a speedrun to earn your first medal.">
        {#snippet action()}<a href="/" onclick={link} class="u-btn u-btn-primary h-8 px-3">Go to Garage</a>{/snippet}
      </EmptyState>
    </div>
  {:else}
    {#if !anyRuns}
      <div class="u-card">
        <EmptyState message="No trophies yet. Finish a speedrun to earn your first medal.">
          {#snippet action()}<a href="/" onclick={link} class="u-btn u-btn-primary h-8 px-3">Go to Garage</a>{/snippet}
        </EmptyState>
      </div>
    {/if}
    {#if res.data && res.data.titles.length}
      <p class="flex flex-wrap gap-2 text-sm">
        {#each res.data.titles as t (t.title)}<span class="rounded-pill bg-medal-gold px-3 py-1 font-semibold text-[var(--medal-gold-ink)]">{TITLE[t.title].name} x{t.count}</span>{/each}
      </p>
    {/if}
    {#each banks as b, i (b.bank_id)}
      {@const c = b.courses.find((x) => x.is_default) ?? b.courses[0] ?? null}
      <section
        bind:this={sections[i]}
        tabindex="-1"
        data-trophy-bank
        aria-labelledby="tb-{b.bank_id}"
        class="u-card flex flex-col gap-4 p-5 focus-visible:outline-2 focus-visible:outline-focus"
        onfocus={() => (current = i)}
      >
        <header class="flex flex-wrap items-center gap-4">
          <Medal medal={c?.record?.medal ?? null} size={56} label={false} />
          <div class="min-w-0 flex-1">
            <h2 id="tb-{b.bank_id}" class="font-display text-xl font-semibold"><a href="/banks/{b.bank_id}" onclick={link} class="hover:underline">{b.bank_name}</a></h2>
            <p class="text-sm text-ink-2">
              {c ? (c.size >= b.item_count ? `Whole bank (${c.size} questions)` : `${c.size} questions`) : `${b.item_count} questions`}{c?.record ? ` · ${c.record.attempts} ${c.record.attempts === 1 ? "run" : "runs"}` : ''}
            </p>
          </div>
          {#if c?.record}
            <div class="text-right">
              <div class="text-xs text-ink-2">{c.record.medal ? MEDAL_NAME[c.record.medal] : 'No medal yet'}</div>
              <div class="font-display text-2xl font-semibold">Best {shortTime(c.record.pb_ms)}</div>
            </div>
          {/if}
        </header>
        {#if c?.record}
          <p class="text-base font-medium" data-testid="next-medal">
            {#if c.next_medal}{MEDAL_NAME[c.next_medal.medal ?? 'bronze']} {shortTime(c.next_medal.target_ms)}, {gapText(c.next_medal.gap_ms)} away.{:else if c.record.medal === 'diamond'}Diamond. You hold the top medal.{/if}
          </p>
          <RunTimesChart runs={c.runs} medals={c.medal_ms} pbMs={c.record.pb_ms} bank={b.bank_name} />
        {:else}
          <p class="text-sm text-ink-2">No runs yet. Try a speedrun.</p>
        {/if}
        <FluencyBar counts={b.fluency} legend />
      </section>
    {/each}
  {/if}
</div>
