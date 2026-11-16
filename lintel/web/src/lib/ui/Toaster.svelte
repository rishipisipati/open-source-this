<script lang="ts">
  import { toasts } from '../stores/toast.svelte';
  import Icon from './Icon.svelte';
  const ICON = { success: 'success', error: 'alert', info: 'info', warn: 'alert' } as const;
  const TONE = { success: 'text-success', error: 'text-danger', info: 'text-info', warn: 'text-warn' } as const;
</script>

<div role="region" aria-label="Notifications" aria-live="polite" class="pointer-events-none fixed bottom-4 right-4 z-[60] flex w-[360px] max-w-[calc(100vw-32px)] flex-col gap-2">
  {#each toasts.items as t (t.id)}
    <div
      role={t.kind === 'error' ? 'alert' : 'status'}
      class="pointer-events-auto flex animate-toast-in items-start gap-3 rounded-md border border-border bg-raised p-3 text-sm shadow-md"
      onmouseenter={() => toasts.pause(t.id)}
      onmouseleave={() => toasts.resume(t.id)}
      onfocusin={() => toasts.pause(t.id)}
      onfocusout={() => toasts.resume(t.id)}
    >
      <Icon name={ICON[t.kind]} class="mt-0.5 {TONE[t.kind]}" />
      <p class="flex-1">{t.message}</p>
      {#if t.action}
        {@const a = t.action}
        <button type="button" class="font-semibold text-accent hover:underline" onclick={() => { a.run(); toasts.dismiss(t.id); }}>{a.label}</button>
      {/if}
      <button type="button" class="text-muted hover:text-fg" aria-label="Dismiss notification" onclick={() => toasts.dismiss(t.id)}><Icon name="x" size={14} /></button>
    </div>
  {/each}
</div>
