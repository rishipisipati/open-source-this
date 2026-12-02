<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, children }: { title: string; children?: Snippet } = $props();
</script>

<div class="flex flex-col items-center justify-center gap-3 px-6 py-14 text-center" role="status">
  <p class="max-w-md text-sm text-fg-muted">{title}</p>
  {#if children}<div class="flex gap-2">{@render children()}</div>{/if}
</div>
