<script lang="ts">
  // Arithmetic card: a ledger of labelled lines; values are pre-formatted by the caller from API numbers.
  export interface Line {
    op: '' | '+' | '−' | '=' | '±';
    label: string;
    value: string;
    explanation?: string;
  }
  let { title, lines, formula, label }: { title: string; lines: Line[]; formula?: string; label?: string } = $props();
</script>

<section class="u-card p-4" aria-label={label ?? title}>
  <h3 class="mb-2 text-sm font-semibold">{title}</h3>
  <dl class="flex flex-col">
    {#each lines as l, i (i)}
      <div class="grid grid-cols-[16px_1fr_auto] items-baseline gap-x-2 py-1.5 {l.op === '=' ? 'mt-1 border-t border-ink-2 font-semibold' : 'border-b border-line'}">
        <span class="num font-mono text-ink-2" aria-hidden="true">{l.op}</span>
        <dt class="text-sm">{l.label}{#if l.explanation}<span class="block text-xs font-normal text-ink-3">{l.explanation}</span>{/if}</dt>
        <dd class="num text-right font-mono text-sm"><span class="sr-only">{l.op === '−' ? 'minus ' : l.op === '+' ? 'plus ' : l.op === '=' ? 'equals ' : ''}</span>{l.value}</dd>
      </div>
    {/each}
  </dl>
  {#if formula}<p class="mt-3 break-words font-mono text-2xs text-ink-3">{formula}</p>{/if}
</section>
