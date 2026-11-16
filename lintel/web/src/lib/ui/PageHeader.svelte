<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, subtitle, actions, children }: { title: string; subtitle?: string; actions?: Snippet; children?: Snippet } = $props();
</script>

<div class="flex flex-wrap items-start gap-4 border-b border-border px-6 py-5">
  <div class="min-w-0 flex-1">
    <h1 tabindex="-1" data-page-title class="font-display text-2xl font-[560] text-fg outline-none">{title}</h1>
    {#if subtitle}<p class="mt-0.5 text-sm text-muted">{subtitle}</p>{/if}
    {@render children?.()}
  </div>
  {#if actions}<div class="flex items-center gap-2">{@render actions()}</div>{/if}
</div>
