<script lang="ts">
  // Brand mark: three short ticks of rising height + lowercase Space Grotesk wordmark.
  let { size = 22, wordmark = true }: { size?: number; wordmark?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2 font-display text-[18px] font-[650] tracking-[-0.02em] text-ink">
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <rect x="3" y="13" width="4" height="8" rx="1" fill="var(--u-accent)" />
    <rect x="10" y="8" width="4" height="13" rx="1" fill="var(--u-accent)" />
    <rect x="17" y="3" width="4" height="18" rx="1" fill="var(--u-accent)" />
  </svg>
  {#if wordmark}<span>hashmark</span>{/if}
</span>
