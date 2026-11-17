<script lang="ts">
  import type { Snippet } from 'svelte';
  import Button from './Button.svelte';
  let {
    message,
    kind = 'error',
    onretry,
    children,
  }: { message: string; kind?: 'error' | 'info'; onretry?: () => void; children?: Snippet } = $props();
</script>

<div
  class="flex flex-wrap items-center gap-3 rounded-md border px-4 py-3 text-sm {kind === 'error'
    ? 'border-danger bg-danger-soft text-text'
    : 'border-border bg-accent-soft text-text'}"
  role={kind === 'error' ? 'alert' : 'status'}
>
  <span class="flex-1">{message}</span>
  {@render children?.()}
  {#if onretry}<Button size="sm" onclick={onretry}>Try again</Button>{/if}
</div>
