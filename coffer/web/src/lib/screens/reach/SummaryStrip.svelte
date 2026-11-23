<script lang="ts">
  import type { ReachSummary } from '../../api/types';
  import { LABELS, labelName, num, plural } from '../../format';

  let { summary, exposuresOpen, onexposures }: { summary: ReachSummary; exposuresOpen: boolean; onexposures: () => void } = $props();
  const t = $derived(summary.totals);
  const dot: Record<string, string> = {
    public: 'bg-label-public',
    internal: 'bg-label-internal',
    confidential: 'bg-label-confidential',
    restricted: 'bg-label-restricted',
  };
</script>

<div class="flex min-h-16 items-center gap-5">
  <div class="shrink-0">
    <p class="font-display text-[1.875rem] leading-8 font-semibold tracking-[-0.02em] text-ink tabular" data-testid="reach-total">
      {num(t.reached_files)} <span class="font-semibold">of</span> {num(t.total_files)}
    </p>
    <p class="mt-0.5 text-xs text-muted">
      files {summary.principal.name} can reach ({t.reach_pct}%)
    </p>
  </div>
  <div class="min-w-0 flex-1">
    <div class="flex h-2 w-full gap-px overflow-hidden rounded-xs bg-reach-none" role="img" aria-label="Reached files by label: {LABELS.map((l) => `${labelName(l)} ${t.reached_by_label[l]}`).join(', ')}">
      {#each LABELS as l (l)}
        {#if t.reached_by_label[l] > 0}
          <span class="h-full {dot[l]}" style="flex-grow:{t.reached_by_label[l]}"></span>
        {/if}
      {/each}
      {#if t.reached_files === 0}<span class="h-full flex-1"></span>{/if}
    </div>
    <ul class="mt-1.5 flex flex-wrap gap-x-3.5 gap-y-1 text-xs whitespace-nowrap text-muted">
      {#each LABELS as l (l)}
        <li class="flex items-center gap-1.5">
          <span class="size-2 rounded-pill {dot[l]}" aria-hidden="true"></span>{labelName(l)}
          <span class="font-mono text-ink tabular">{num(t.reached_by_label[l])}</span>
        </li>
      {/each}
    </ul>
  </div>
  <button
    class="h-7 shrink-0 rounded-md border px-2.5 text-xs font-semibold
      {summary.exposures_count > 0 ? 'border-warn bg-warn-soft text-warn hover:brightness-95' : 'border-line-strong bg-raised text-muted hover:bg-sunken'}
      {exposuresOpen ? 'outline-2 outline-offset-1 outline-warn' : ''}"
    aria-pressed={exposuresOpen}
    onclick={onexposures}
  >
    {summary.exposures_count > 0 ? plural(summary.exposures_count, 'exposure') : 'No exposures'}
  </button>
</div>
