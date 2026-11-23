<script lang="ts">
  import { toasts } from '../../toast.svelte';
  import Icon from './Icon.svelte';
</script>

<div class="pointer-events-none fixed inset-x-0 bottom-5 z-60 flex flex-col items-center gap-2">
  {#each toasts.items as t (t.id)}
    <div
      class="fade-in pointer-events-auto flex min-h-10 max-w-140 items-center gap-3 rounded-md bg-ink py-2 pr-2 pl-4 text-sm text-canvas shadow-pop"
      role={t.kind === 'error' ? 'alert' : 'status'}
    >
      {#if t.kind === 'error'}<Icon name="alert" size={16} />{/if}
      <span class="flex-1">{t.message}</span>
      {#if t.action}
        {@const action = t.action}
        <button
          class="h-7 rounded-sm px-2 font-semibold underline underline-offset-2 hover:bg-canvas/10"
          onclick={() => {
            toasts.dismiss(t.id);
            void action.run();
          }}>{action.label}</button
        >
      {/if}
      <button class="flex size-7 items-center justify-center rounded-sm hover:bg-canvas/10" aria-label="Dismiss" onclick={() => toasts.dismiss(t.id)}>
        <Icon name="x" size={14} />
      </button>
    </div>
  {/each}
</div>
