<script lang="ts">
  import { dismiss, toasts } from '../stores/toast.svelte';
  const bar = { success: 'bg-success', info: 'bg-info', warn: 'bg-warn', error: 'bg-danger' } as const;
</script>

<div class="pointer-events-none fixed bottom-4 left-1/2 z-[60] flex w-[360px] max-w-[calc(100vw-2rem)] -translate-x-1/2 flex-col gap-2" role="status" aria-live="polite">
  {#each toasts as t (t.id)}
    <div
      class="toast pointer-events-auto flex items-center gap-3 overflow-hidden rounded-md border border-border bg-surface-raised py-2.5 pr-2 pl-4 text-sm shadow-md"
      role={t.kind === 'error' ? 'alert' : undefined}
    >
      <span class="absolute top-0 bottom-0 left-0 w-[3px] {bar[t.kind]}" aria-hidden="true"></span>
      <span class="flex-1">{t.message}</span>
      {#if t.action}
        <button
          type="button"
          class="h-7 rounded-md px-2 text-sm font-[550] text-accent-fg hover:bg-accent-subtle"
          onclick={() => {
            t.action?.run();
            dismiss(t.id);
          }}>{t.action.label}</button
        >
      {/if}
      <button type="button" class="h-7 rounded-md px-2 text-xs text-fg-muted hover:bg-surface-sunken" aria-label="Dismiss" onclick={() => dismiss(t.id)}>Close</button>
    </div>
  {/each}
</div>
