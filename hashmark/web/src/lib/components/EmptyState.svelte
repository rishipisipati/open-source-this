<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, message, action, compact = false }: { title?: string; message: string; action?: Snippet; compact?: boolean } = $props();
</script>

<div class="flex flex-col items-center justify-center gap-3 text-center {compact ? 'py-6' : 'py-16'}" data-state="empty">
  <svg width="36" height="36" viewBox="0 0 24 24" fill="none" aria-hidden="true" class="text-ink-3">
    <rect x="3" y="3" width="18" height="18" rx="4" stroke="currentColor" stroke-width="1.5" />
    <path d="M3 9h18" stroke="currentColor" stroke-width="1.5" stroke-dasharray="2 2" />
  </svg>
  {#if title}<p class="font-display text-base font-semibold text-ink">{title}</p>{/if}
  <p class="max-w-md text-sm text-ink-2">{message}</p>
  {#if action}{@render action()}{/if}
</div>
