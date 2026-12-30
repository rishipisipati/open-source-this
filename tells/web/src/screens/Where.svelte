<script lang="ts">
  import Missing from '../components/Missing.svelte';
  import ScreenHead from '../components/ScreenHead.svelte';
  import Table from '../components/Table.svelte';
  import MatchModal from '../overlays/MatchModal.svelte';
  import { engine } from '../lib/engine.svelte';
  import { APP_LABEL, CHANNEL_LABEL, month, num, pct, range } from '../lib/format';
  import { CHANNELS, type Channel, type MatchSuggestion, type QuarterChannels, type ViewModel } from '../lib/protocol';
  import { ui } from '../lib/ui.svelte';
  let { view }: { view: ViewModel } = $props();
  const w = $derived(view.where.data);
  let matching = $state<MatchSuggestion | null>(null);

  /** Per year: the share of each channel (permille, from the counts the worker gave). */
  function years(quarters: QuarterChannels[]) {
    const by = new Map<string, number[]>();
    for (const q of quarters) {
      const y = q.quarter.slice(0, 4);
      const acc = by.get(y) ?? [0, 0, 0, 0];
      q.counts.forEach((c, i) => (acc[i]! += c));
      by.set(y, acc);
    }
    return [...by.entries()].map(([year, counts]) => {
      const total = counts.reduce((a, b) => a + b, 0);
      return {
        year,
        total,
        counts,
        segs: counts
          .map((c, i) => ({ channel: CHANNELS[i]! as Channel, share: total ? Math.round((1000 * c) / total) : 0 }))
          .filter((s) => s.share > 0),
      };
    });
  }
  const people = $derived((w?.people ?? []).slice(0, 8));
  const suggested = $derived(view.matches.filter((m) => m.state === 'suggested'));
  const decided = $derived(view.matches.filter((m) => m.state !== 'suggested'));
</script>

<ScreenHead title="Where you talk" />

{#if suggested.length > 0 || decided.length > 0}
  <section class="mb-10">
    <h2 class="serif mb-2 text-xl">Same person on two apps?</h2>
    <p class="mb-4 text-sm text-muted">Nothing is merged until you confirm it.</p>
    <ul class="grid gap-3">
      {#each suggested as m (m.a + m.b)}
        <li class="flex flex-wrap items-center gap-x-4 gap-y-2">
          <span><bdi class="name">{m.aName}</bdi> on {APP_LABEL[m.aApp]} and <bdi class="name">{m.bName}</bdi> on {APP_LABEL[m.bApp]}</span>
          <span class="flex gap-2">
            <button type="button" class="btn btn-secondary" onclick={() => (matching = m)}>Review</button>
            <button type="button" class="btn btn-primary" onclick={() => engine.setMatch(m.a, m.b, 'confirm')}>Confirm</button>
            <button type="button" class="btn btn-secondary" onclick={() => engine.setMatch(m.a, m.b, 'reject')}>Reject</button>
          </span>
        </li>
      {/each}
      {#each decided as m (m.a + m.b)}
        <li class="flex flex-wrap items-center gap-x-4 gap-y-2 text-sm">
          <span><bdi>{m.aName}</bdi> ({APP_LABEL[m.aApp]}) and <bdi>{m.bName}</bdi> ({APP_LABEL[m.bApp]}): {m.state === 'confirmed' ? 'same person' : 'kept separate'}.</span>
          <button type="button" class="link" onclick={() => engine.setMatch(m.a, m.b, 'clear')}>Undo</button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if !view.where.available || !w}
  <Missing missing={view.where.missing} />
{:else}
  {#if w.stat.overlap}
    <p class="mb-6 text-sm">Compared over {range(w.stat.overlap)}, when all these exports have data.</p>
  {/if}
  <ol class="grid gap-10">
    {#each people as person (person.personKey)}
      {const ys = $derived(years(person.quarters))}
      <li>
        <h2 class="serif text-xl"><bdi>{person.name}</bdi></h2>
        {#each person.moves as mv, i (i)}
          <p class="serif mt-1 text-lg">
            <bdi class="name">{person.name}</bdi>: {CHANNEL_LABEL[mv.from]} until {month(mv.month)}, then {CHANNEL_LABEL[mv.to]}.
          </p>
        {/each}
        <div class="mt-3 grid gap-1" role="img" aria-label="{person.name}: share of messages by app and year">
          {#each ys as y (y.year)}
            <div class="row" aria-hidden="true">
              <span class="tnum text-xs text-muted">{y.year}</span>
              <span class="band">
                {#each y.segs as s (s.channel)}
                  <span class="seg bg-{s.channel}" style:width="{s.share / 10}%">
                    {#if s.share >= 250}<span class={['seg-label', s.channel === 'messenger_e2ee' && 'on-light']}>{CHANNEL_LABEL[s.channel]}</span>{/if}
                  </span>
                {/each}
              </span>
            </div>
          {/each}
        </div>
        <details class="mt-2 text-sm">
          <summary class="text-muted">Show as table</summary>
          <Table
            caption="{person.name}: messages by app and year"
            head={['Year', ...CHANNELS.map((c) => CHANNEL_LABEL[c])]}
            rows={ys.map((y) => [y.year, ...y.counts.map((c, i) => `${num(c)} (${pct(y.segs.find((s) => s.channel === CHANNELS[i])?.share ?? 0)})`)])}
            numeric={[1, 2, 3, 4]}
          />
        </details>
      </li>
    {/each}
  </ol>
  <p class="mt-6 text-xs text-muted">
    n&nbsp;=&nbsp;{num(w.stat.n)}. {range(w.stat.range)}.
    <button type="button" class="link" onclick={() => ui.go('coverage')}>What's in here</button>
  </p>
{/if}
{#if matching}<MatchModal match={matching} onclose={() => (matching = null)} />{/if}

<style>
  .row { display: grid; grid-template-columns: 2.75rem 1fr; gap: 0.5rem; align-items: center; }
  .band { display: flex; height: 22px; border-radius: var(--radius-sm); overflow: hidden; background: var(--color-heat-0); }
  .seg { display: flex; align-items: center; height: 100%; overflow: hidden; }
  .seg + .seg { border-left: 2px solid var(--color-paper); }
  .seg-label { padding: 0 0.375rem; font-size: var(--text-xs); color: var(--color-paper); white-space: nowrap; }
  @media (prefers-color-scheme: dark) { .seg-label { color: var(--color-paper); } }
  .seg-label.on-light { color: var(--color-ink); }
</style>
