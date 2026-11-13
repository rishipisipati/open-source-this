<script lang="ts">
  /** Bottom-right toast stack (max 3, newest bottom). Auto-dismiss 5 s, paused on hover/focus; errors persist. */
  import Check from '@lucide/svelte/icons/check';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Info from '@lucide/svelte/icons/info';
  import X from '@lucide/svelte/icons/x';
  import { toasts, type Toast } from '../stores/ui.svelte';
  import { portal } from './overlay';

  const timers = new Map<number, { left: number; started: number; handle: ReturnType<typeof setTimeout> | null }>();

  function start(t: Toast) {
    if (t.timeout === 0) return;
    const s = timers.get(t.id) ?? { left: t.timeout, started: 0, handle: null };
    s.started = Date.now();
    s.handle = setTimeout(() => toasts.dismiss(t.id), s.left);
    timers.set(t.id, s);
  }
  function pause(t: Toast) {
    const s = timers.get(t.id);
    if (!s || !s.handle) return;
    clearTimeout(s.handle);
    s.handle = null;
    s.left = Math.max(800, s.left - (Date.now() - s.started));
  }
  $effect(() => {
    for (const t of toasts.items) if (!timers.has(t.id)) start(t);
    for (const id of [...timers.keys()]) if (!toasts.items.some((t) => t.id === id)) timers.delete(id);
  });
</script>

<div use:portal class="pointer-events-none fixed right-4 bottom-4 z-[60] flex w-[min(360px,calc(100vw-2rem))] flex-col gap-2">
  <div role="status" aria-live="polite" class="contents">
    {#each toasts.items.filter((t) => t.tone !== 'error') as t (t.id)}
      {@render toast(t)}
    {/each}
  </div>
  <div role="alert" class="contents">
    {#each toasts.items.filter((t) => t.tone === 'error') as t (t.id)}
      {@render toast(t)}
    {/each}
  </div>
</div>

{#snippet toast(t: Toast)}
  <div
    class="toast pointer-events-auto flex items-start gap-2.5 rounded-lg px-3.5 py-3 text-sm shadow-lg"
    style="animation:toast-in var(--duration-base) var(--ease-out)"
    onmouseenter={() => pause(t)}
    onmouseleave={() => start(t)}
    onfocusin={() => pause(t)}
    onfocusout={() => start(t)}
    role="presentation"
  >
    {#if t.tone === 'success'}
      <Check size={16} strokeWidth={1.8} class="toast-ok mt-0.5 shrink-0" aria-hidden="true" />
    {:else if t.tone === 'info'}
      <Info size={16} strokeWidth={1.6} class="mt-0.5 shrink-0 opacity-80" aria-hidden="true" />
    {:else}
      <TriangleAlert size={16} strokeWidth={1.6} class="toast-bad mt-0.5 shrink-0" aria-hidden="true" />
    {/if}
    <p class="min-w-0 flex-1 leading-5">{t.message}</p>
    {#each t.actions as a (a.label)}
      <button
        type="button"
        class="toast-action shrink-0 text-sm font-semibold underline-offset-3 hover:underline"
        onclick={() => {
          a.run();
          toasts.dismiss(t.id);
        }}>{a.label}</button
      >
    {/each}
    <button type="button" class="-mr-1 grid size-5 shrink-0 place-items-center rounded-sm opacity-70 hover:opacity-100" aria-label="Dismiss notification" onclick={() => toasts.dismiss(t.id)}>
      <X size={14} strokeWidth={1.6} />
    </button>
  </div>
{/snippet}

<style>
  .toast {
    background: var(--color-text);
    color: var(--color-bg);
  }
  .toast :global(.toast-ok) {
    color: color-mix(in oklab, var(--color-success) 55%, var(--color-bg));
  }
  .toast :global(.toast-bad) {
    color: color-mix(in oklab, var(--color-danger) 55%, var(--color-bg));
  }
  .toast-action {
    color: color-mix(in oklab, var(--color-accent-soft) 85%, var(--color-bg));
  }
  :global([data-theme='dark']) .toast {
    background: var(--color-surface-raised);
    color: var(--color-text);
    border: 1px solid var(--color-border);
  }
  :global([data-theme='dark']) .toast :global(.toast-ok) {
    color: var(--color-success);
  }
  :global([data-theme='dark']) .toast :global(.toast-bad) {
    color: var(--color-danger);
  }
  :global([data-theme='dark']) .toast-action {
    color: var(--color-accent);
  }
  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-theme='light'])) .toast {
      background: var(--color-surface-raised);
      color: var(--color-text);
      border: 1px solid var(--color-border);
    }
    :global(:root:not([data-theme='light'])) .toast :global(.toast-ok) {
      color: var(--color-success);
    }
    :global(:root:not([data-theme='light'])) .toast-action {
      color: var(--color-accent);
    }
  }
</style>
