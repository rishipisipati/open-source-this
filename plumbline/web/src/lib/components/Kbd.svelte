<script lang="ts">
  import type { Snippet } from 'svelte';
  let { children, class: cls = '' }: { children: Snippet; class?: string } = $props();
</script>

<kbd
  class="inline-flex h-[18px] min-w-[18px] items-center justify-center rounded-xs border border-border-strong bg-surface px-1 font-mono text-2xs leading-none font-medium text-fg-muted {cls}"
  >{@render children()}</kbd
>
