<script lang="ts">
  // Locus mark: a point on a curve. Fills use tokens so it works in both themes.
  let { size = 24, wordmark = true }: { size?: number; wordmark?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2 text-[15px] font-bold tracking-[-0.01em] text-ink">
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <rect x="0" y="0" width="24" height="24" rx="6" fill="var(--u-accent)" />
    <path d="M12 3.5v17M3.5 12h17" stroke="var(--u-ink-inverse)" stroke-opacity=".35" stroke-width="1" />
    <path d="M4.5 16.5 C8 16.5 8.5 7.5 12 7.5 S16 16.5 19.5 16.5" stroke="var(--u-ink-inverse)" stroke-width="2" stroke-linecap="round" />
    <circle cx="12" cy="12" r="2.2" fill="var(--u-ink-inverse)" />
  </svg>
  {#if wordmark}<span>Locus</span>{/if}
</span>
