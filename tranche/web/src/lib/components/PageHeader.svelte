<script lang="ts">
  import type { Snippet } from 'svelte';
  interface Props {
    title: string;
    overline?: string;
    sub?: Snippet;
    actions?: Snippet;
    titleExtra?: Snippet;
  }
  let { title, overline, sub, actions, titleExtra }: Props = $props();
</script>

<div class="flex flex-wrap items-end gap-x-4 gap-y-3">
  <div class="min-w-0">
    {#if overline}<p class="caps-label">{overline}</p>{/if}
    <h1 tabindex="-1" class="page-title mt-0.5 outline-none">{title}{@render titleExtra?.()}</h1>
    {#if sub}<div class="mt-1 text-sm text-text-muted">{@render sub()}</div>{/if}
  </div>
  {#if actions}<div class="ml-auto flex flex-wrap items-center gap-2">{@render actions()}</div>{/if}
</div>
