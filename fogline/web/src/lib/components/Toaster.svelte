<script lang="ts">
  import { toasts, type Toast } from '../stores/toast.svelte';
  import Icon from './Icon.svelte';

  const stripe: Record<Toast['kind'], string> = { success: 'bg-good', info: 'bg-info', warn: 'bg-warn', error: 'bg-bad' };
  const tint: Record<Toast['kind'], string> = { success: 'text-good', info: 'text-info', warn: 'text-warn', error: 'text-bad' };
  const glyph: Record<Toast['kind'], string> = { success: 'check', info: 'info', warn: 'alert', error: 'alert' };
  const polite = $derived(toasts.items.filter((t) => t.kind !== 'error'));
  const errors = $derived(toasts.items.filter((t) => t.kind === 'error'));
</script>

{#snippet card(t: Toast)}
  <div class="pointer-events-auto relative flex w-full items-center gap-3 overflow-hidden rounded-lg bg-surface-3 py-3 pr-2 pl-4 shadow-2">
    <span class="absolute inset-y-0 left-0 w-[3px] {stripe[t.kind]}"></span>
    <span class={tint[t.kind]}><Icon name={glyph[t.kind]} size={16} /></span>
    <p class="flex-1 text-sm">{t.text}</p>
    {#if t.action}
      <button
        type="button"
        class="rounded-md px-2 py-1 text-sm font-medium text-accent hover:bg-surface-2"
        onclick={() => {
          t.action?.run();
          toasts.dismiss(t.id);
        }}>{t.action.label}</button
      >
    {/if}
    <button type="button" class="rounded-md p-1 text-muted hover:text-fg" aria-label="Dismiss" onclick={() => toasts.dismiss(t.id)}>
      <Icon name="x" size={14} />
    </button>
  </div>
{/snippet}

<div class="pointer-events-none fixed inset-x-0 bottom-4 z-50 flex flex-col items-center gap-2 px-4">
  <div role="alert" class="flex w-full max-w-[360px] flex-col gap-2 empty:hidden">
    {#each errors as t (t.id)}{@render card(t)}{/each}
  </div>
  <div role="status" aria-live="polite" class="flex w-full max-w-[360px] flex-col gap-2">
    {#each polite as t (t.id)}{@render card(t)}{/each}
  </div>
</div>
