<script lang="ts">
  import { toasts } from '../stores/toasts.svelte';
  import Icon from './Icon.svelte';
</script>

<div class="stack" aria-live="polite">
  {#each toasts.items as t (t.id)}
    <div class="toast k-{t.kind}" role={t.kind === 'crit' ? 'alert' : 'status'}>
      <p>{t.message}</p>
      {#if t.action}
        {@const a = t.action}
        <button type="button" class="act" onclick={() => { a.run(); toasts.dismiss(t.id); }}>{a.label}</button>
      {/if}
      <button type="button" class="x" aria-label="Dismiss" onclick={() => toasts.dismiss(t.id)}><Icon name="x" size={14} /></button>
    </div>
  {/each}
</div>

<style>
  .stack { position: fixed; right: 16px; bottom: 16px; display: flex; flex-direction: column; gap: 8px; z-index: var(--z-toast); }
  .toast {
    width: 320px; max-width: calc(100vw - 32px); background: var(--surface); box-shadow: var(--shadow-2); border-radius: var(--radius-md);
    border-left: 3px solid var(--info); display: flex; align-items: center; gap: 8px; padding: 10px 8px 10px 12px;
    animation: pop-in var(--duration-base) var(--ease-out); border-top: 1px solid var(--line); border-right: 1px solid var(--line); border-bottom: 1px solid var(--line);
  }
  .k-ok { border-left-color: var(--ok); }
  .k-warn { border-left-color: var(--warn); }
  .k-crit { border-left-color: var(--crit); }
  p { margin: 0; flex: 1; color: var(--fg); }
  .act { all: unset; cursor: pointer; color: var(--accent); font-weight: 500; padding: 2px 6px; border-radius: var(--radius-sm); }
  .act:hover { background: var(--accent-soft); }
  .act:focus-visible, .x:focus-visible { outline: 2px solid var(--focus-ring); }
  .x { all: unset; cursor: pointer; color: var(--fg-subtle-text); display: grid; place-items: center; width: 22px; height: 22px; border-radius: var(--radius-sm); }
  .x:hover { background: var(--surface-2); }
</style>
