<script lang="ts">
  let { size = 24, wordmark = true }: { size?: number; wordmark?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2.5 text-fg">
  <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" class="text-accent" fill="none">
    <g stroke="currentColor" stroke-width="2" stroke-linecap="round">
      <path d="M3 7h18" />
      <path d="M3 12h13" opacity="0.6" />
      <path d="M3 17h7" opacity="0.3" />
    </g>
  </svg>
  {#if wordmark}
    <span class="text-lg font-semibold tracking-[-0.01em]">Fogline</span>
  {/if}
</span>
