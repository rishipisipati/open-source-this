<script lang="ts">
  import type { Snippet } from 'svelte';
  import Button from './Button.svelte';
  let {
    title,
    message,
    onretry,
    actions,
    compact = false,
  }: { title?: string; message: string; onretry?: () => void; actions?: Snippet; compact?: boolean } = $props();
</script>

<div role="alert" class="flex items-start gap-3 rounded-md border border-danger/40 bg-danger-soft px-4 {compact ? 'py-2' : 'py-3'} text-sm" data-state="error">
  <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" class="mt-0.5 shrink-0 text-danger-ink">
    <circle cx="8" cy="8" r="7" fill="none" stroke="currentColor" stroke-width="1.5" />
    <path d="M8 4.5v4.2M8 11v.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
  </svg>
  <div class="flex-1 text-ink">{#if title}<p class="font-semibold">{title}</p>{/if}<p class={title ? "text-ink-2" : ""}>{message}</p></div>
  {#if actions}<div class="flex shrink-0 gap-2">{@render actions()}</div>{/if}
  {#if onretry}<Button size="sm" onclick={onretry}>Retry</Button>{/if}
</div>
