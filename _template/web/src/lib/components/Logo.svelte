<script lang="ts">
  // Placeholder mark: the designer replaces it per project.
  let { size = 22, wordmark = true }: { size?: number; wordmark?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2 text-[16px] font-[650] tracking-[-0.01em] text-ink">
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <rect x="3" y="3" width="18" height="18" rx="5" fill="var(--u-accent)" />
    <path d="M8 12h8M12 8v8" stroke="var(--u-ink-inverse)" stroke-width="2" stroke-linecap="round" />
  </svg>
  {#if wordmark}<span>__APP_NAME__</span>{/if}
</span>
