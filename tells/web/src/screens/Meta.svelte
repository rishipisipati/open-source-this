<script lang="ts">
  import Missing from '../components/Missing.svelte';
  import ScreenHead from '../components/ScreenHead.svelte';
  import Table from '../components/Table.svelte';
  import { SOURCE_LABEL, month, num, range } from '../lib/format';
  import type { InterestStatus, ViewModel } from '../lib/protocol';
  import { ui } from '../lib/ui.svelte';
  let { view }: { view: ViewModel } = $props();
  const m = $derived(view.meta.data);
  type Filter = 'all' | InterestStatus;
  let filter = $state<Filter>('all');
  const ORDER: Record<InterestStatus, number> = { stale: 0, backed: 1, unbacked: 2 };
  const rows = $derived(
    [...(m?.interests ?? [])]
      .filter((i) => filter === 'all' || i.status === filter)
      .sort((a, b) => ORDER[a.status] - ORDER[b.status]),
  );
  const backed = $derived(m?.interests.filter((i) => i.status !== 'unbacked').length ?? 0);
  const stale = $derived(m?.interests.filter((i) => i.status === 'stale').length ?? 0);
  /** What took over after a stale topic: the strongest unlisted topic that started later. */
  const since = (last: string | null) =>
    m?.unlisted.filter((u) => !last || u.since > last).sort((a, b) => b.evidence - a.evidence)[0] ?? null;

  let q = $state('');
  let page = $state(0);
  const PAGE = 10;
  const ads = $derived((m?.advertisers.names ?? []).filter((n) => n.toLowerCase().includes(q.trim().toLowerCase())));
  const pages = $derived(Math.max(1, Math.ceil(ads.length / PAGE)));
  $effect(() => {
    void q;
    page = 0;
  });
  const lead = $derived(
    m
      ? `Meta lists ${num(m.interests.length)} interests for you. ${num(backed)} match something you liked or followed${stale ? `, and ${num(stale)} of those you stopped liking a while ago` : ''}.`
      : null,
  );
</script>

<ScreenHead title="You, according to Meta" {lead} />

{#if !view.meta.available || !m}
  <Missing missing={view.meta.missing} />
{:else}
  <fieldset class="mb-6 flex flex-wrap gap-x-5 gap-y-1 text-sm">
    <legend class="sr-only">Show</legend>
    {#each [['all', 'All'], ['stale', 'Stale'], ['backed', 'Matches'], ['unbacked', 'Misses']] as [v, label] (v)}
      <label class="flex items-center gap-2"><input type="radio" autocomplete="off" name="mfilter" value={v} bind:group={filter} />{label}</label>
    {/each}
  </fieldset>

  <table class="ledger">
    <caption class="sr-only">Meta's guesses beside what you did</caption>
    <thead>
      <tr><th scope="col">Meta's guess</th><th scope="col">What you did</th></tr>
    </thead>
    <tbody>
      {#each rows as i, k (i.label + i.source + k)}
        {const after = $derived(i.status === 'stale' ? since(i.lastEvidence) : null)}
        <tr class={i.status}>
          <th scope="row">
            <span class="guess serif">{i.label}</span>
            <span class="block text-xs text-muted">{SOURCE_LABEL[i.source]}{#if i.status === 'stale' && i.lastEvidence}<span class="text-accent">, last seen {month(i.lastEvidence)}</span>{/if}</span>
          </th>
          <td>
            <span class="sr-only">What you did: </span>
            {#if i.status === 'backed'}
              You liked or followed {num(i.evidence)} {i.topic} things, the last in {month(i.lastEvidence)}.
            {:else if i.status === 'stale'}
              {`Your last ${i.topic} like was ${month(i.lastEvidence)}.` + (after ? ` Since then: ${num(after.evidence)} ${after.topic} likes and follows.` : '')}
            {:else}
              Nothing you liked or followed mentions this.
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
  {#if rows.length === 0}<p class="mt-4 text-sm">None in this group.</p>{/if}
  <p class="mt-3 text-xs text-muted">
    Matching is by name and keyword, so some pairs will be missed. n&nbsp;=&nbsp;{num(m.stat.n)}. {range(m.stat.range)}.
    <button type="button" class="link" onclick={() => ui.go('coverage')}>What's in here</button>
  </p>

  <h2 class="serif mt-12 mb-3 text-xl">Things you like that Meta's list leaves out</h2>
  {#if m.unlisted.length === 0}
    <p>Everything you like a lot is on Meta's list.</p>
  {:else}
    <ul class="grid gap-2">
      {#each m.unlisted as u (u.topic)}
        <li class="serif text-lg">{u.topic}: {num(u.evidence)} likes and follows since {month(u.since)}.</li>
      {/each}
    </ul>
  {/if}

  {#if m.topics.length > 0}
    <h2 class="serif mt-12 mb-3 text-xl">Your likes by topic and year</h2>
    <Table
      caption="Your likes and follows by topic and year"
      captionHidden={true}
      head={['Topic', ...[...new Set(m.topics.flatMap((t) => t.byYear.map((y) => y.year)))].sort().map(String)]}
      rows={m.topics.map((t) => {
        const years = [...new Set(m.topics.flatMap((x) => x.byYear.map((y) => y.year)))].sort();
        return [t.topic, ...years.map((yr) => num(t.byYear.find((y) => y.year === yr)?.count ?? 0))];
      })}
      numeric={Array.from({ length: 12 }, (_, i) => i + 1)}
    />
  {/if}

  <h2 class="serif mt-12 mb-3 text-xl">Advertisers with your information</h2>
  <p>{num(m.advertisers.count)} advertisers.</p>
  {#if m.advertisers.names.length > 0}
    <label class="mt-4 block max-w-sm text-sm font-medium" for="ad-search">Search advertisers</label>
    <input id="ad-search" class="field mt-1 max-w-sm" type="search" autocomplete="off" bind:value={q} />
    <ul class="mt-4 grid gap-1 text-sm">
      {#each ads.slice(page * PAGE, page * PAGE + PAGE) as a (a)}<li class="rule-b py-1.5">{a}</li>{/each}
    </ul>
    {#if ads.length === 0}<p class="mt-2 text-sm">No advertiser matches that.</p>{/if}
    {#if pages > 1}
      <div class="mt-3 flex items-center gap-3 text-sm">
        <button type="button" class="btn btn-secondary" disabled={page === 0} onclick={() => page--}>Previous</button>
        <span class="tnum">Page {page + 1} of {pages}</span>
        <button type="button" class="btn btn-secondary" disabled={page >= pages - 1} onclick={() => page++}>Next</button>
      </div>
    {/if}
  {/if}
{/if}

<style>
  .ledger { width: 100%; border-collapse: collapse; }
  .ledger thead th { text-align: left; font-weight: 500; color: var(--color-muted); font-size: var(--text-sm); padding: 0 1.5rem 0.5rem 0; border-bottom: 1px solid var(--color-ink); }
  .ledger thead th + th, .ledger td { padding-left: 1.5rem; border-left: 1px solid var(--color-rule); }
  .ledger th[scope='row'], .ledger td { text-align: left; vertical-align: top; padding-top: 1rem; padding-bottom: 1rem; border-bottom: 1px solid var(--color-rule); }
  .ledger th[scope='row'] { padding-right: 1.5rem; font-weight: 400; width: 45%; }
  .guess { font-size: var(--text-xl); line-height: 1.3; }
  .ledger td { font-size: var(--text-base); }
  @media (max-width: 39.99rem) {
    .ledger thead { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
    .ledger tr { display: block; padding: 0.75rem 0; border-bottom: 1px solid var(--color-rule); }
    .ledger th[scope='row'], .ledger td { display: block; width: auto; border: 0; padding: 0; }
    .ledger td { margin-top: 0.375rem; }
  }
</style>
