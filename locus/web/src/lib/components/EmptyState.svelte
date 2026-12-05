<script lang="ts">
  import type { Snippet } from 'svelte';
  let { message, title, action, compact = false }: { message: string; title?: string; action?: Snippet; compact?: boolean } = $props();
</script>

<div class="flex flex-col items-center justify-center gap-3 text-center {compact ? 'py-6' : 'py-16'}" data-state="empty">
  <svg width="40" height="40" viewBox="0 0 40 40" fill="none" aria-hidden="true" class="text-ink-3">
    <rect x="2" y="2" width="36" height="36" rx="9" stroke="currentColor" stroke-width="1.5" />
    <path d="M20 6v28M6 20h28" stroke="currentColor" stroke-opacity=".35" stroke-width="1" />
    <path d="M8 28c6 0 7-15 12-15s6 15 12 15" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-dasharray="2 3" />
  </svg>
  {#if title}<h2 class="text-[15px] font-semibold text-ink">{title}</h2>{/if}
  <p class="max-w-md text-sm text-ink-2 {title ? '-mt-2' : ''}">{message}</p>
  {#if action}{@render action()}{/if}
</div>
