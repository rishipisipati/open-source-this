<script lang="ts">
  import type { TraceStep } from '../api/types';
  import { DOMAIN_LABEL, fmtTheta } from '../format';

  let { steps, hovered = $bindable(null), live = true }: { steps: TraceStep[]; hovered?: number | null; live?: boolean } = $props();
  const rows = $derived([...steps].reverse());
</script>

<ol aria-label="Step annotations" aria-live={live ? 'polite' : 'off'} class="flex flex-col">
  {#each rows as s, i (s.seq)}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <li
      tabindex="0"
      class="border-b border-border px-6 py-3 text-sm transition-colors duration-200 {hovered === s.seq || (hovered === null && i === 0) ? 'bg-accent-soft' : ''}"
      onfocus={() => (hovered = s.seq)}
      onblur={() => (hovered = null)}
      onpointerenter={() => (hovered = s.seq)}
      onpointerleave={() => (hovered = null)}
    >
      <div class="flex items-center gap-2">
        <span class="font-mono font-bold">#{s.seq}</span>
        <span class="rounded-pill bg-bg-sunk px-2 py-0.5 text-xs font-semibold">{DOMAIN_LABEL[s.domain]}</span>
        <span class="ml-auto font-mono text-xs text-muted">b {fmtTheta(s.b)} · info {s.info.toFixed(2)}</span>
      </div>
      <p class="mt-1 text-muted">{s.reason}</p>
      <p class="mt-1 flex items-center gap-1.5 font-mono text-xs">
        <span class="size-2 rounded-pill {s.correct ? 'bg-correct' : 'bg-incorrect'}" aria-hidden="true"></span>
        <span class="font-sans text-sm font-semibold">{s.correct ? 'Correct' : 'Incorrect'}</span>
        → θ {fmtTheta(s.theta_after)}, SE {s.se_after.toFixed(2)}
        {#if s.true_theta !== null}<span class="ml-auto text-muted">true θ {fmtTheta(s.true_theta)}</span>{/if}
      </p>
    </li>
  {:else}
    <li class="px-6 py-4 text-sm text-muted">No answers yet. Each answered item adds a step here.</li>
  {/each}
</ol>
