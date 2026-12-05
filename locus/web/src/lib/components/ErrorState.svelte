<script lang="ts">
  import type { Snippet } from 'svelte';
  import Button from './Button.svelte';
  let {
    message,
    title,
    onretry,
    retryLabel = 'Retry',
    compact = false,
    actions,
  }: { message: string; title?: string; onretry?: () => void; retryLabel?: string; compact?: boolean; actions?: Snippet } = $props();
</script>

{#if title}
  <div role="alert" class="mx-auto flex max-w-md flex-col items-center gap-3 px-4 py-16 text-center" data-state="error">
    <span class="grid h-10 w-10 place-items-center rounded-full bg-danger-soft text-danger-ink" aria-hidden="true">
      <svg width="18" height="18" viewBox="0 0 16 16"><path d="M8 4.5v4.2M8 11v.5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
    </span>
    <h2 class="text-[15px] font-semibold">{title}</h2>
    <p class="-mt-2 text-sm text-ink-2">{message}</p>
    <div class="flex gap-2">
      {@render actions?.()}
      {#if onretry}<Button variant="primary" onclick={onretry}>{retryLabel}</Button>{/if}
    </div>
  </div>
{:else}
  <div role="alert" class="flex items-start gap-3 rounded-md border border-danger/40 bg-danger-soft px-4 {compact ? 'py-2' : 'py-3'} text-sm" data-state="error">
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" class="mt-0.5 shrink-0 text-danger-ink">
      <circle cx="8" cy="8" r="7" fill="none" stroke="currentColor" stroke-width="1.5" />
      <path d="M8 4.5v4.2M8 11v.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
    </svg>
    <p class="flex-1 text-ink">{message}</p>
    {@render actions?.()}
    {#if onretry}<Button size="sm" onclick={onretry}>{retryLabel}</Button>{/if}
  </div>
{/if}
