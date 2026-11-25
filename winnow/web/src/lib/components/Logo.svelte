<script lang="ts">
  // Winnow mark: a shallow winnowing basket with three grains falling, the middle one lower.
  // Basket in ink (currentColor), grains in accent. See handoff/design/spec.md section 1.
  let { size = 22, wordmark = true }: { size?: number; wordmark?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2 text-[16px] font-[600] tracking-[-0.01em] text-ink">
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path d="M3.5 7.5c2.2 3.2 5 4.8 8.5 4.8s6.3-1.6 8.5-4.8" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
    <path d="M6.5 6.5h11" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" opacity=".5" />
    <ellipse cx="8" cy="16.5" rx="1.4" ry="1.9" fill="var(--u-accent)" />
    <ellipse cx="12" cy="19.5" rx="1.4" ry="1.9" fill="var(--u-accent)" />
    <ellipse cx="16" cy="16.5" rx="1.4" ry="1.9" fill="var(--u-accent)" />
  </svg>
  {#if wordmark}<span>winnow</span>{/if}
</span>
