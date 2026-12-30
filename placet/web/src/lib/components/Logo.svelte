<script lang="ts">
  // Wordmark only (spec: "Placet" 16px/600, no tagline, no mark).
  let { size = 16 }: { size?: number } = $props();
</script>

<span class="inline-flex items-center font-semibold tracking-[-0.01em] text-ink" style="font-size: {size}px">Placet</span>
