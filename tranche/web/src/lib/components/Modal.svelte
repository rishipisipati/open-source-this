<script lang="ts">
  /** Centred dialog (components.md): 440 wide, radius-lg, fade + scale. `alert` → role="alertdialog". */
  import type { Snippet } from 'svelte';
  import { onMount, tick } from 'svelte';
  import { portal, trapFocus, holdInert, focusables } from './overlay';

  interface Props {
    title: string;
    alert?: boolean;
    onclose: () => void;
    children: Snippet;
    actions?: Snippet;
    width?: 'sm' | 'md' | 'lg';
    initialFocus?: string;
  }
  let { title, alert = false, onclose, children, actions, width = 'sm', initialFocus }: Props = $props();
  let box: HTMLElement | undefined = $state();
  const returnTo = typeof document !== 'undefined' ? (document.activeElement as HTMLElement | null) : null;
  const titleId = `modal-title-${Math.random().toString(36).slice(2, 8)}`;
  const descId = `${titleId}-desc`;

  onMount(() => {
    const release = holdInert();
    void tick().then(() => {
      if (!box) return;
      const t = (initialFocus ? box.querySelector<HTMLElement>(initialFocus) : null) ?? focusables(box)[0];
      t?.focus();
    });
    return () => {
      release();
      if (returnTo && document.contains(returnTo)) returnTo.focus();
    };
  });
  const w = $derived(width === 'lg' ? 'max-w-[40rem]' : width === 'md' ? 'max-w-[32rem]' : 'max-w-[27.5rem]');
</script>

<div use:portal class="fixed inset-0 z-50 grid place-items-center p-4" role="presentation">
  <div class="backdrop absolute inset-0" role="presentation" onclick={onclose} style="animation:fade-in var(--duration-base)"></div>
  <div
    bind:this={box}
    use:trapFocus
    role={alert ? 'alertdialog' : 'dialog'}
    aria-modal="true"
    aria-labelledby={titleId}
    aria-describedby={descId}
    tabindex="-1"
    class="relative w-full {w} rounded-lg border border-border bg-surface-raised p-5 shadow-lg"
    style="animation:pop-in var(--duration-base) var(--ease-out)"
    onkeydown={(e) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onclose();
      }
    }}
  >
    <h2 id={titleId} class="text-lg font-semibold">{title}</h2>
    <div id={descId} class="mt-2 text-sm text-text-muted">
      {@render children()}
    </div>
    {#if actions}<div class="mt-5 flex justify-end gap-2">{@render actions()}</div>{/if}
  </div>
</div>
