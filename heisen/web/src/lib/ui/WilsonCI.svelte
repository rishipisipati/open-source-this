<script lang="ts">
  import { pct } from '../format';
  let {
    rate,
    low,
    high,
    flips,
    runs,
    bar = true,
  }: { rate: number; low: number; high: number; flips: number; runs: number; bar?: boolean } = $props();
  const pm = $derived(Math.round(Math.max(high - rate, rate - low) * 100));
  const tip = $derived(
    `Flip rate ${pct(rate)}, 95% Wilson interval ${Math.round(low * 100)}-${Math.round(high * 100)}%, ${flips} flips in ${runs} runs`,
  );
</script>

<span class="inline-flex items-center gap-2" title={tip}>
  <span class="mono">{pct(rate)}<span class="text-muted"> ±{pm}</span></span>
  {#if bar}
    <svg width="60" height="6" viewBox="0 0 60 6" aria-hidden="true" class="shrink-0">
      <rect x="0" y="2.5" width="60" height="1" fill="var(--h-border-strong)" />
      <rect
        x={low * 60}
        y="1"
        width={Math.max(1, (high - low) * 60)}
        height="4"
        rx="2"
        fill="var(--h-flaky)"
        opacity=".35"
      />
      <rect x={Math.min(58, rate * 60) - 1} y="0" width="2" height="6" fill="var(--h-flaky)" />
    </svg>
  {/if}
  <span class="sr-only">{tip}</span>
</span>
