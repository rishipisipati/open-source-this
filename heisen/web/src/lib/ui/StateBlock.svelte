<script lang="ts">
  import type { Snippet } from 'svelte';
  import { ApiError } from '../api/client';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  let {
    title,
    body,
    error = null,
    onretry,
    actions,
    compact = false,
  }: {
    title: string;
    body?: string;
    error?: unknown;
    onretry?: () => void;
    actions?: Snippet;
    compact?: boolean;
  } = $props();
  const reqId = $derived(error instanceof ApiError ? error.requestId : null);
</script>

<div
  class="flex flex-col items-center px-6 text-center {compact ? 'py-8' : 'py-16'}"
  role={error ? 'alert' : undefined}
>
  <div
    class="mb-3 grid size-10 place-items-center rounded-[10px] border border-border bg-surface-2 text-muted"
  >
    {#if error}<Icon name="alert" size={18} />{:else}<svg
        width="22"
        height="22"
        viewBox="0 0 22 22"
        aria-hidden="true"
      >
        <g fill="currentColor" opacity=".45">
          <rect x="4" y="4" width="4" height="4" rx="1" /><rect
            x="9"
            y="4"
            width="4"
            height="4"
            rx="1"
          /><rect x="14" y="4" width="4" height="4" rx="1" /><rect
            x="4"
            y="9"
            width="4"
            height="4"
            rx="1"
          /><rect x="14" y="9" width="4" height="4" rx="1" /><rect
            x="4"
            y="14"
            width="4"
            height="4"
            rx="1"
          /><rect x="9" y="14" width="4" height="4" rx="1" /><rect
            x="14"
            y="14"
            width="4"
            height="4"
            rx="1"
          />
        </g><rect x="9" y="9" width="4" height="4" rx="1" fill="none" stroke="currentColor" />
      </svg>{/if}
  </div>
  <h2 class="text-[15px] font-semibold">{title}</h2>
  {#if body}<p class="mt-1 max-w-[46ch] text-sm text-muted">{body}</p>{/if}
  {#if reqId}<p class="mono mt-2 text-xs text-muted">request id {reqId}</p>{/if}
  {#if onretry || actions}
    <div class="mt-4 flex flex-wrap justify-center gap-2">
      {#if onretry}<Button onclick={onretry}>Retry</Button>{/if}
      {#if actions}{@render actions()}{/if}
    </div>
  {/if}
</div>
