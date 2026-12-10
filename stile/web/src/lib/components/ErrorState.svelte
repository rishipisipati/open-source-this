<script lang="ts">
  import Button from './Button.svelte';
  let {
    title,
    message,
    onretry,
    retryLabel = 'Try again',
    compact = false,
  }: { title?: string; message: string; onretry?: () => void; retryLabel?: string; compact?: boolean } = $props();
</script>

<div role="alert" class="flex items-start gap-3 rounded-md border border-danger bg-danger-soft px-4 {compact ? 'py-2' : 'py-3'} text-sm" data-state="error">
  <div class="flex-1">
    {#if title}<p class="font-semibold text-ink">{title}</p>{/if}
    <p class="text-ink">{message}</p>
  </div>
  {#if onretry}<Button size="sm" onclick={onretry}>{retryLabel}</Button>{/if}
</div>
