<script lang="ts">
  import { dismiss, toasts } from '../toast.svelte';
  import Icon from './Icon.svelte';
</script>

<div class="pointer-events-none fixed inset-x-0 bottom-6 z-[60] flex justify-center px-4">
  <div role="status" aria-live="polite" class="contents">
    {#if toasts.current && toasts.current.kind === 'info'}
      {@const t = toasts.current}
      <div class="toast-in pointer-events-auto flex items-center gap-4 rounded-md bg-text py-2.5 pr-2 pl-4 text-sm text-bg shadow-lg">
        <span>{t.message}</span>
        {#if t.undo}<button type="button" class="rounded-sm px-2 py-1 font-semibold underline" onclick={() => { t.undo?.(); dismiss(t.id); }}>Undo</button>{/if}
        <button type="button" class="rounded-sm p-1.5" aria-label="Dismiss" onclick={() => dismiss(t.id)}><Icon name="close" size={14} /></button>
      </div>
    {/if}
  </div>
  <div role="alert" class="contents">
    {#if toasts.current && toasts.current.kind === 'error'}
      {@const t = toasts.current}
      <div class="toast-in pointer-events-auto flex items-center gap-4 rounded-md border border-danger bg-danger-soft py-2.5 pr-2 pl-4 text-sm text-text shadow-lg">
        <span>{t.message}</span>
        <button type="button" class="rounded-sm p-1.5" aria-label="Dismiss" onclick={() => dismiss(t.id)}><Icon name="close" size={14} /></button>
      </div>
    {/if}
  </div>
</div>
