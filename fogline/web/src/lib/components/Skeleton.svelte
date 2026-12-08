<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';

  /** Renders its children (skeleton blocks) only after 400 ms, so fast loads don't flash. */
  let { children, label = 'Loading' }: { children: Snippet; label?: string } = $props();
  let shown = $state(false);
  onMount(() => {
    const t = setTimeout(() => (shown = true), 400);
    return () => clearTimeout(t);
  });
</script>

<div aria-busy="true" aria-label={label} role="status">
  {#if shown}{@render children()}{/if}
</div>
