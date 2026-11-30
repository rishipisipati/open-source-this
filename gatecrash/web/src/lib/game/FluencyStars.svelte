<script lang="ts">
  import type { FluencyLevel } from '../api/types';
  import { FLUENCY } from './speedrun';
  // 3-star scale for an item's fluency level (from the API). New 0, Learned 1, Fluent 2, Locked in 3 + padlock.
  let { level }: { level: FluencyLevel } = $props();
  const f = $derived(FLUENCY.find((x) => x.key === level) ?? FLUENCY[0]!);
  const star = 'M7 1.2 8.7 5l4.1.4-3.1 2.8.9 4.1L7 10.2 3.4 12.3l.9-4.1L1.2 5.4 5.3 5z';
</script>

<span class="inline-flex items-center gap-0.5" role="img" aria-label="{f.label}, {f.stars} of 3 stars" title={f.label}>
  {#each [1, 2, 3] as i (i)}
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
      <path d={star} fill={i <= f.stars ? `var(--fluency-${f.key})` : 'none'} stroke={i <= f.stars ? `var(--fluency-${f.key})` : 'var(--fluency-new)'} stroke-width="1.2" stroke-linejoin="round" />
    </svg>
  {/each}
  {#if level === 'locked'}
    <svg width="12" height="12" viewBox="0 0 14 14" aria-hidden="true"><rect x="2.5" y="6" width="9" height="6.5" rx="1.2" fill="var(--fluency-locked)" /><path d="M4.5 6V4.5a2.5 2.5 0 0 1 5 0V6" fill="none" stroke="var(--fluency-locked)" stroke-width="1.6" /></svg>
  {/if}
</span>
