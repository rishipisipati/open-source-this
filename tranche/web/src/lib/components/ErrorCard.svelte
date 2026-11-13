<script lang="ts">
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Button from './Button.svelte';
  import type { ApiError } from '../api/client';
  import { problemText } from '../api/copy';

  interface Props {
    what: string;
    error: ApiError | null;
    onretry?: () => void;
    overviewHref?: string | null;
  }
  let { what, error, onretry, overviewHref = null }: Props = $props();
  const message = $derived(error ? (error.status === 0 ? problemText(error) : (error.problem?.detail ?? error.problem?.title ?? problemText(error))) : '');
</script>

<div class="banner banner-danger my-2 items-start p-4" role="alert">
  <TriangleAlert size={16} strokeWidth={1.6} class="mt-0.5 text-danger" aria-hidden="true" />
  <div class="min-w-0 flex-1">
    <p class="font-semibold">Couldn’t load {what}</p>
    {#if message}<p class="mt-0.5 text-sm text-text-muted">{message}</p>{/if}
    {#if error?.requestId}<p class="num mt-1 text-xs text-text-muted">Request id {error.requestId}</p>{/if}
    <div class="mt-3 flex gap-2">
      {#if onretry}<Button variant="primary" size="sm" onclick={onretry}>Retry</Button>{/if}
      {#if overviewHref}<Button size="sm" href={overviewHref}>Go to Overview</Button>{/if}
    </div>
  </div>
</div>
