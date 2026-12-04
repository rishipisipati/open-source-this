<script lang="ts">
  import { toasts } from '../toast.svelte';
  import Icon from './Icon.svelte';
  import IconButton from './IconButton.svelte';
  const meta = {
    success: { icon: 'check', border: 'border-l-success', fg: 'text-success-fg' },
    info: { icon: 'info', border: 'border-l-info', fg: 'text-info-fg' },
    warning: { icon: 'warn', border: 'border-l-warning', fg: 'text-warning-fg' },
    error: { icon: 'alert', border: 'border-l-danger', fg: 'text-danger-fg' },
  };
</script>

<div class="pointer-events-none fixed bottom-4 left-4 z-[60] flex w-[380px] max-w-[calc(100vw-2rem)] flex-col gap-2">
  {#each toasts.items as t (t.id)}
    <div
      role={t.kind === 'error' ? 'alert' : 'status'}
      class="pointer-events-auto flex items-start gap-2.5 rounded-md border border-l-[3px] border-border bg-surface py-2.5 pr-2 pl-3 shadow-md {meta[t.kind].border}"
      data-testid="toast"
    >
      <span class="mt-0.5 {meta[t.kind].fg}"><Icon name={meta[t.kind].icon} /></span>
      <p class="min-w-0 flex-1 text-sm text-fg">{t.message}</p>
      {#if t.action}
        <button
          type="button"
          class="h-6 rounded-sm px-1.5 text-sm font-semibold text-accent-fg hover:bg-accent-soft"
          onclick={() => {
            t.action?.run();
            toasts.dismiss(t.id);
          }}>{t.action.label}</button
        >
      {/if}
      <IconButton icon="x" label="Dismiss" size="xs" onclick={() => toasts.dismiss(t.id)} />
    </div>
  {/each}
</div>
