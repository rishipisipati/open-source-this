<script lang="ts">
  import VesselMark from './VesselMark.svelte';
  let { size = 24, wordmark = true }: { size?: number; wordmark?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2.5 font-display text-[17px] font-[500] tracking-[-0.01em] whitespace-nowrap text-ink">
  <VesselMark {size} />
  {#if wordmark}<span>Church of Zero Memory</span>{/if}
</span>
