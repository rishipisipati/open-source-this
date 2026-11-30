<script lang="ts">
  import type { FluencyCounts } from '../api/types';
  import { FLUENCY, fluencySummary } from './speedrun';
  // 4-segment stacked bar New / Learned / Fluent / Locked in (counts from the API), optional legend.
  let { counts, legend = false, compact = false }: { counts: FluencyCounts; legend?: boolean; compact?: boolean } = $props();
  const total = $derived(counts.new + counts.learned + counts.fluent + counts.locked);
  const good = $derived(counts.fluent + counts.locked);
</script>

<div class="flex flex-col gap-1.5">
  <div class="flex items-center justify-between gap-2 text-sm">
    <span class="font-medium text-ink">{good} of {total} Fluent{compact ? '' : ' or better'}</span>
  </div>
  <div class="flex h-2.5 overflow-hidden rounded-pill bg-surface-2" role="img" aria-label={fluencySummary(counts)}>
    {#each FLUENCY as f (f.key)}
      {#if counts[f.key] > 0}<span class="h-full" style="width:{(counts[f.key] / Math.max(1, total)) * 100}%;background:var(--fluency-{f.key})"></span>{/if}
    {/each}
  </div>
  {#if legend}
    <ul class="mt-1 grid gap-x-4 gap-y-1 text-xs text-ink-2 sm:grid-cols-2">
      {#each FLUENCY as f (f.key)}
        <li class="flex items-center gap-1.5">
          <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
            {#if f.key === 'new'}<circle cx="7" cy="7" r="5" fill="none" stroke="var(--fluency-new)" stroke-width="2" />
            {:else if f.key === 'learned'}<circle cx="7" cy="7" r="5" fill="var(--fluency-learned)" /><circle cx="7" cy="7" r="1.6" fill="white" />
            {:else if f.key === 'fluent'}<circle cx="7" cy="7" r="5" fill="var(--fluency-fluent)" /><circle cx="5" cy="7" r="1.3" fill="white" /><circle cx="9" cy="7" r="1.3" fill="white" />
            {:else}<rect x="2.5" y="6" width="9" height="6.5" rx="1.2" fill="var(--fluency-locked)" /><path d="M4.5 6V4.5a2.5 2.5 0 0 1 5 0V6" fill="none" stroke="var(--fluency-locked)" stroke-width="1.6" />{/if}
          </svg>
          <span><strong class="font-semibold text-ink">{f.label} {counts[f.key]}</strong>: {f.meaning}</span>
        </li>
      {/each}
    </ul>
  {/if}
</div>
