<script lang="ts">
  let { size = 22, wordmark = true }: { size?: number; wordmark?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2 text-[16px] font-[650] tracking-[-0.01em] text-ink">
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <rect x="3" y="3" width="18" height="18" rx="4" stroke="var(--u-accent)" stroke-width="2" />
    <rect x="3" y="3" width="18" height="6" rx="3" fill="var(--u-accent-soft)" stroke="var(--u-accent)" stroke-width="2" />
    <rect x="6" y="12" width="12" height="6" rx="1" fill="var(--u-accent)" />
  </svg>
  {#if wordmark}<span>Ullage</span>{/if}
</span>
