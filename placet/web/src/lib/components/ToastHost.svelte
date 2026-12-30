<script lang="ts">
  import { toasts } from '../stores/toast.svelte';
  import Glyph from './Glyph.svelte';
  const GLYPH = { success: 'check', info: 'info', warn: 'alert', error: 'cross' } as const;
</script>

<div class="u-toasts" role="region" aria-label="Notifications">
  <div role="status" aria-live="polite" class="contents">
    {#each toasts.items.filter((t) => t.kind !== 'error') as t (t.id)}
      {@render toast(t)}
    {/each}
  </div>
  <div role="alert" aria-live="assertive" class="contents">
    {#each toasts.items.filter((t) => t.kind === 'error') as t (t.id)}
      {@render toast(t)}
    {/each}
  </div>
</div>

{#snippet toast(t: (typeof toasts.items)[number])}
  <div class="u-toast u-toast-{t.kind}" data-testid="toast">
    <span class="u-toast-glyph"><Glyph name={GLYPH[t.kind]} size={14} /></span>
    <p class="min-w-0 flex-1">{t.message}</p>
    {#if t.action}
      <button
        type="button"
        class="u-btn u-btn-ghost h-7 px-2 font-semibold text-accent"
        onclick={() => {
          t.action?.run();
          toasts.dismiss(t.id);
        }}>{t.action.label}</button
      >
    {/if}
    <button type="button" class="u-btn u-btn-ghost h-7 w-7 px-0 text-ink-3" aria-label="Dismiss" onclick={() => toasts.dismiss(t.id)}>
      <svg width="10" height="10" viewBox="0 0 14 14" aria-hidden="true"><path d="M3 3l8 8M11 3l-8 8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
    </button>
  </div>
{/snippet}
