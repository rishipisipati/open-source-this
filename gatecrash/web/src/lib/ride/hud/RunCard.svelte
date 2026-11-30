<script lang="ts">
  import type { RideSummary } from '../../api/types';
  import { link } from '../../router.svelte';
  import { MEDAL_NAME, TITLE, deltaText, gapText, runTime, secs } from '../../game/speedrun';
  import Medal from '../../game/Medal.svelte';
  import Button from '../../components/Button.svelte';
  import Kbd from '../../components/Kbd.svelte';
  import ErrorState from '../../components/ErrorState.svelte';
  import Skeleton from '../../components/Skeleton.svelte';
  // Speedrun finish: everything shown is the server's run summary (GET /rides/{id}).
  let {
    sum,
    error,
    reduced,
    onagain,
    onretry,
    onsave,
    againEl = $bindable(null),
  }: { sum: RideSummary | null; error: string | null; reduced: boolean; onagain: () => void; onretry: () => void; onsave: () => void; againEl?: HTMLButtonElement | null } = $props();
  const run = $derived(sum?.run);
  const misses = $derived(sum ? Math.round(sum.ride.penalty_ms / 5000) : 0);
  const headline = $derived(!run ? '' : run.attempt === 1 || run.pb_before_ms == null ? 'First run done. This is your time to beat.' : run.is_pb ? 'New personal best!' : 'Course cleared.');
</script>

<div class="hud-strong hud flex w-[640px] max-w-full flex-col gap-4 p-6" role="dialog" aria-modal="true" aria-labelledby="run-h" data-testid="run-card">
  {#if error}
    <h2 id="run-h" class="font-display text-2xl font-semibold">Couldn't save this run</h2>
    <ErrorState message="Your time wasn't recorded. Run again to try for a record." onretry={onretry} />
    <Button variant="primary" bind:el={againEl} onclick={onagain}>Run again <Kbd>R</Kbd></Button>
  {:else if !sum || !run}
    <div class="flex flex-col gap-3" aria-busy="true">
      <h2 id="run-h" class="font-display text-xl font-semibold">Checking your time...</h2>
      <Skeleton width="40%" height={48} /><Skeleton width="80%" /><Skeleton width="70%" />
    </div>
  {:else}
    <h2 id="run-h" class="font-display text-2xl font-semibold">{headline}</h2>
    <div class="flex items-center gap-5">
      <Medal medal={run.medal} size={96} label={false} shine={!reduced} />
      <div>
        <div class="font-display text-xl font-semibold">{run.medal ? MEDAL_NAME[run.medal] : 'No medal yet'}</div>
        <div class="hud-num text-[64px] leading-[64px]" data-testid="official-time">{runTime(sum.ride.official_ms)}</div>
        <div class="text-sm text-hud-ink-2">Official time{misses ? ` · includes +${secs(sum.ride.penalty_ms)} s from ${misses} miss${misses === 1 ? '' : 'es'}` : ''}</div>
      </div>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      {#if run.pb_delta_ms == null}
        <span class="chip none">First run on this course</span>
      {:else if run.is_pb}
        <span class="chip ahead">▼ {secs(run.pb_delta_ms)} s new personal best</span>
      {:else}
        <span class="chip behind">▲ {secs(run.pb_delta_ms)} s from your best</span>
      {/if}
      <span class="text-sm">{run.next_medal ? `${MEDAL_NAME[run.next_medal.medal ?? 'bronze']} is ${gapText(run.next_medal.gap_ms)} away.` : run.medal === 'diamond' ? "That's the top medal." : ''}</span>
    </div>
    {#if run.splits.length}
      <table class="w-full text-sm" aria-label="Splits">
        <thead><tr class="text-left text-hud-ink-2"><th class="py-1 font-medium">Split</th><th class="font-medium">Time</th><th class="font-medium">vs best</th></tr></thead>
        <tbody>
          {#each run.splits as s (s.index)}
            <tr class="border-t border-hud-line">
              <td class="py-1">{s.index}</td>
              <td class="hud-num" class:underline={s.best}>{runTime(s.split_ms)}</td>
              <td>{#if s.pb_delta_ms == null}<span class="text-hud-ink-2">-</span>{:else}<span class="chip sm {s.pb_delta_ms < 0 ? 'ahead' : 'behind'}">{deltaText(s.pb_delta_ms)}</span>{/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if run.sum_of_best_ms != null}<p class="text-sm">Sum of best splits <span class="hud-num underline">{runTime(run.sum_of_best_ms)}</span></p>{/if}
    {/if}
    <p class="text-sm">Newly Fluent: <strong>{run.newly_fluent} question{run.newly_fluent === 1 ? '' : 's'}</strong></p>
    {#if run.titles.length}
      <ul class="flex flex-col gap-1">
        {#each run.titles as t (t)}<li class="text-sm"><span class="chip title">{TITLE[t].name}</span> {TITLE[t].how}</li>{/each}
      </ul>
    {/if}
    <div class="flex flex-wrap gap-2">
      <Button variant="primary" bind:el={againEl} onclick={onagain}>Run again <Kbd>R</Kbd></Button>
      <Button onclick={onsave}>Save image</Button>
      <a href="/trophies" onclick={link} class="u-btn u-btn-secondary h-8 px-3">Trophy room</a>
      <a href="/" onclick={link} class="u-btn u-btn-ghost h-8 px-3">Garage</a>
    </div>
  {/if}
</div>

<style>
  .chip { display: inline-block; border-radius: 999px; padding: 3px 12px; font-weight: 700; font-size: 14px; }
  .chip.sm { padding: 1px 8px; font-size: 12px; }
  .chip.ahead { background: var(--delta-ahead); color: var(--delta-ahead-ink); }
  .chip.behind { background: var(--delta-behind); color: var(--delta-behind-ink); }
  .chip.none { background: var(--u-hud-track); color: var(--u-hud-ink); }
  .chip.title { background: var(--medal-gold); color: var(--medal-gold-ink); }
</style>
