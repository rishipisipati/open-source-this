<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  let { icon = 'folder', title, body, action }: { icon?: string; title: string; body: string; action?: Snippet } = $props();
</script>

<div class="flex max-w-md flex-col items-start gap-3 p-6">
  <span class="flex size-14 items-center justify-center rounded-pill bg-sunken text-muted"><Icon name={icon} size={28} /></span>
  <div class="flex flex-col gap-1">
    <h2 class="text-base font-semibold text-ink">{title}</h2>
    <p class="text-sm text-muted">{body}</p>
  </div>
  {#if action}<div>{@render action()}</div>{/if}
</div>
