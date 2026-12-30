<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, lead = null, children }: { title: string; lead?: string | null; children?: Snippet } = $props();
</script>

<header class="mb-8 border-b border-ink pb-4">
  <h1 id="screen-title" tabindex="-1" class="serif text-2xl lg:text-3xl">{title}</h1>
  {#if lead}<p class="serif mt-3 text-lg lg:text-xl">{lead}</p>{/if}
  {#if children}{@render children()}{/if}
</header>
