<script lang="ts">
  // Stile mark: two steps over a rail, in accent. Wordmark Source Sans 3 at 600.
  let { size = 22, wordmark = true }: { size?: number; wordmark?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2 text-lg font-semibold text-accent-ink">
  <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path d="M4 19h5v-5h5V9h6" stroke="var(--u-accent)" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" />
    <path d="M4 5v14" stroke="var(--u-accent)" stroke-width="2.2" stroke-linecap="round" />
  </svg>
  {#if wordmark}<span>Stile</span>{/if}
</span>
