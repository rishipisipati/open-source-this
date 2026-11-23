<script lang="ts">
  import Icon from './Icon.svelte';
  import Button from './Button.svelte';
  import type { ApiError } from '../../api/client';

  let { title, error, onretry }: { title: string; error: ApiError | null; onretry?: () => void } = $props();
</script>

<div class="flex max-w-lg flex-col items-start gap-3 p-6" role="alert">
  <span class="flex size-14 items-center justify-center rounded-pill bg-danger-soft text-danger"><Icon name="alert" size={28} /></span>
  <div class="flex flex-col gap-1">
    <h2 class="text-base font-semibold text-ink">{title}</h2>
    {#if error}<p class="text-sm text-muted">{error.detail}</p>{/if}
  </div>
  {#if onretry}<Button variant="primary" icon="refresh" onclick={onretry}>Try again</Button>{/if}
  {#if error?.requestId}<p class="font-mono text-xs text-muted">Request {error.requestId}</p>{/if}
</div>
