<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    title,
    message,
    action,
    compact = false,
  }: { title?: string; message: string; action?: Snippet; compact?: boolean } = $props();
</script>

<div class="flex flex-col items-center justify-center gap-2 text-center {compact ? 'py-6' : 'py-16'}" data-state="empty">
  {#if title}<h2 class="text-base font-semibold text-ink">{title}</h2>{/if}
  <p class="max-w-md text-sm text-ink-2">{message}</p>
  {#if action}<div class="mt-2">{@render action()}</div>{/if}
</div>
