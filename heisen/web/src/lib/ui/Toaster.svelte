<script lang="ts">
  import { toasts } from '../state/toasts.svelte';
  import { fly } from 'svelte/transition';
  import Icon from './Icon.svelte';
</script>

<div class="toaster" aria-live="polite">
  {#each toasts.items as t (t.id)}
    <div
      class="toast"
      role={t.kind === 'error' ? 'alert' : 'status'}
      class:err={t.kind === 'error'}
      transition:fly={{ y: 8, duration: 120 }}
    >
      <span class="flex-1">{t.message}</span>
      {#if t.undo}
        <button
          class="btn btn-ghost btn-sm text-accent"
          onclick={async () => {
            toasts.dismiss(t.id);
            await t.undo?.();
          }}
        >
          Undo
        </button>
      {/if}
      <button class="btn btn-ghost btn-sm btn-icon" aria-label="Dismiss" onclick={() => toasts.dismiss(t.id)}>
        <Icon name="x" size={14} />
      </button>
    </div>
  {/each}
</div>

<style>
  .toaster {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 60;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(360px, calc(100vw - 32px));
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 8px 8px 14px;
    border-radius: 8px;
    background: var(--h-surface);
    border: 1px solid var(--h-border-strong);
    box-shadow: var(--h-shadow-2);
    font-size: 13px;
  }
  .toast.err {
    border-color: var(--h-fail);
  }
  @media (max-width: 639.98px) {
    .toaster {
      bottom: calc(68px + env(safe-area-inset-bottom));
    }
  }
</style>
