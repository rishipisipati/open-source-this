<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, sub, actions, lead }: { title: string; sub?: string; actions?: Snippet; lead?: Snippet } = $props();
</script>

<header class="flex min-h-14 shrink-0 flex-wrap items-center gap-3 border-b border-border bg-bg px-6 py-2">
  <div class="flex min-w-0 items-center gap-3">
    <h1 class="text-lg font-semibold tracking-tight">{title}</h1>
    {#if sub}<span class="text-sm text-fg-muted">{sub}</span>{/if}
    {#if lead}{@render lead()}{/if}
  </div>
  {#if actions}<div class="ml-auto flex items-center gap-2">{@render actions()}</div>{/if}
</header>
