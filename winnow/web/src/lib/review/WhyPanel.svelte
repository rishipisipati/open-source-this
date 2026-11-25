<script lang="ts">
  import type { Why } from '../api/types';
  import { RULE_LABEL, FIELD_LABEL } from '../coding';
  import { decimal, int, dateTime } from '../format';
  import ScoreBar from '../components/ScoreBar.svelte';
  // Why panel: the actual inputs behind each grouping and flag. Suggestions only; people decide.
  let { why, minCodes }: { why: Why; minCodes?: string } = $props();
  const maxW = $derived(Math.max(0.0001, ...(why.ranking?.terms ?? []).map((t) => Math.abs(t.weight))));
</script>

<div class="flex flex-col gap-4 text-sm">
  <section aria-labelledby="why-priv">
    <h3 id="why-priv" class="u-section-h mt-0">Privilege rules</h3>
    {#if why.privilege_hits.length === 0}
      <p class="text-ink-2">No privilege rules matched.</p>
    {:else}
      <dl class="flex flex-col gap-2">
        {#each why.privilege_hits as h, i (i)}
          <div class="rounded-sm border border-dotted border-line-strong p-2">
            <dt class="font-medium">{RULE_LABEL[h.rule] ?? h.rule}</dt>
            <dd class="break-all font-mono text-xs">“{h.matched}”</dd>
            <dd class="text-xs text-ink-3">Matched in {FIELD_LABEL[h.field] ?? h.field}{h.line != null ? `, line ${h.line}` : ''} · rule {h.rule_detail}</dd>
          </div>
        {/each}
      </dl>
    {/if}
  </section>
  <section aria-labelledby="why-rank">
    <h3 id="why-rank" class="u-section-h mt-0">Why ranked here</h3>
    {#if !why.ranking}
      <p class="text-ink-2">Ranking terms appear after the model is trained{minCodes ? ` (${minCodes})` : ''}.</p>
    {:else}
      <p class="mb-2 flex items-center gap-2 text-ink-2">Score <ScoreBar value={why.ranking.score} /> <span class="text-xs text-ink-3">model trained {dateTime(why.ranking.trained_at)}</span></p>
      <ul class="flex flex-col gap-1">
        {#each why.ranking.terms as t (t.term)}
          {@const w = Math.round((Math.abs(t.weight) / maxW) * 60)}
          <li class="grid grid-cols-[1fr_52px_64px_64px] items-center gap-1">
            <span class="truncate">{t.term}</span>
            <span class="num text-right font-mono text-xs">{t.weight >= 0 ? '+' : '−'}{decimal(Math.abs(t.weight), 2)}</span>
            <span class="flex justify-end" aria-hidden="true">{#if t.weight < 0}<i class="block h-1.5 bg-chart-1 opacity-60" style="width: {w}px"></i>{/if}</span>
            <span class="flex" aria-hidden="true">{#if t.weight >= 0}<i class="block h-1.5 bg-chart-1" style="width: {w}px"></i>{/if}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
  <section aria-labelledby="why-group">
    <h3 id="why-group" class="u-section-h mt-0">Groupings</h3>
    <dl class="grid grid-cols-[96px_1fr] gap-x-2 gap-y-1.5">
      <dt class="text-ink-3">Thread</dt><dd>{why.thread.explanation}</dd>
      {#if why.thread.inclusive_reason}<dt class="text-ink-3">Inclusive</dt><dd>{why.thread.inclusive_reason}</dd>{/if}
      <dt class="text-ink-3">Duplicates</dt>
      <dd>{why.duplicates.copy_count > 1 ? `${int(why.duplicates.copy_count)} identical copies held by ${why.duplicates.custodians.join(', ')}` : 'No exact duplicates'} <span class="block font-mono text-2xs text-ink-3">sha256 {why.duplicates.sha256.slice(0, 4)}…{why.duplicates.sha256.slice(-4)}</span></dd>
      <dt class="text-ink-3">Near-dup</dt>
      <dd>{why.near_dup ? `Jaccard ${decimal(why.near_dup.jaccard, 2)} with the pivot (${int(why.near_dup.shingles_shared)} of ${int(why.near_dup.shingles_total)} 5-word shingles shared; threshold ${decimal(why.near_dup.threshold, 2)})` : 'Not in a near-duplicate group'}</dd>
    </dl>
  </section>
</div>
