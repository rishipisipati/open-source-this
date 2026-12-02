<script lang="ts">
  import { ApiError } from '../api/client';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';
  let { message, error, onretry }: { message: string; error?: unknown; onretry?: () => void } = $props();
  const code = $derived(error instanceof ApiError ? `${error.code}${error.status ? ` · ${error.status}` : ''}` : null);
</script>

<div class="flex flex-col items-center justify-center gap-3 px-6 py-14 text-center" role="alert">
  <span class="text-danger-fg"><Icon name="alert" size={20} /></span>
  <p class="text-sm text-fg">{message}</p>
  {#if code}<p class="num text-xs text-fg-muted">{code}</p>{/if}
  {#if onretry}<Button variant="secondary" onclick={onretry}>Retry</Button>{/if}
</div>
