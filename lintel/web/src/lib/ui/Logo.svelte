<script lang="ts">
  let { text = true }: { text?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2">
  <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true" class="text-accent"><path d="M1 2h18v2H1zM4 4h2v14H4zM14 4h2v14h-2z" fill="currentColor" /></svg>
  {#if text}<span class="font-display text-xl font-semibold text-fg" style="font-variation-settings:'opsz' 72">Lintel</span>{/if}
</span>
