<script lang="ts">
  /**
   * Right-side form drawer (components.md "Modals & drawers", flows F0.3): 480 px, focus trapped,
   * background inert, Esc closes (inline "Discard changes?" bar when dirty), ⌘/Ctrl+Enter submits.
   */
  import type { Snippet } from 'svelte';
  import { onMount, tick } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import IconButton from './IconButton.svelte';
  import Button from './Button.svelte';
  import { portal, trapFocus, holdInert, focusables } from './overlay';

  interface Props {
    title: string;
    subtitle?: string;
    dirty?: boolean;
    onclose: () => void;
    onsubmit?: () => void;
    children: Snippet;
    footer?: Snippet;
    banner?: Snippet;
    initialFocus?: string;
    wide?: boolean;
  }
  let { title, subtitle, dirty = false, onclose, onsubmit, children, footer, banner, initialFocus, wide = false }: Props = $props();

  let panel: HTMLElement | undefined = $state();
  let confirming = $state(false);
  const returnTo = typeof document !== 'undefined' ? (document.activeElement as HTMLElement | null) : null;
  const titleId = `drawer-title-${Math.random().toString(36).slice(2, 8)}`;

  onMount(() => {
    const release = holdInert();
    void tick().then(() => {
      if (!panel) return;
      const target = (initialFocus ? panel.querySelector<HTMLElement>(initialFocus) : null) ?? focusables(panel.querySelector('[data-drawer-body]') ?? panel)[0];
      target?.focus();
    });
    return () => {
      release();
      if (returnTo && document.contains(returnTo)) returnTo.focus();
    };
  });

  export function requestClose(): void {
    if (dirty && !confirming) {
      confirming = true;
      void tick().then(() => panel?.querySelector<HTMLElement>('[data-keep-editing]')?.focus());
      return;
    }
    onclose();
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (confirming) confirming = false;
      else requestClose();
    } else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && onsubmit) {
      e.preventDefault();
      onsubmit();
    }
  }
</script>

<div use:portal class="fixed inset-0 z-40" role="presentation">
  <div
    class="backdrop absolute inset-0"
    style="animation:fade-in var(--duration-slow) var(--ease-in-out)"
    role="presentation"
    onclick={requestClose}
  ></div>
  <div
    bind:this={panel}
    use:trapFocus
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    tabindex="-1"
    onkeydown={onkey}
    class="absolute top-0 right-0 bottom-0 flex w-full flex-col border-l border-border bg-surface-raised shadow-lg md:top-[var(--spacing-topbar)] {wide ? 'md:w-[40rem]' : 'md:w-drawer'}"
    style="animation:slide-in-right var(--duration-slow) var(--ease-in-out)"
  >
    <header class="flex h-14 shrink-0 items-center gap-3 border-b border-border px-5">
      <div class="min-w-0 flex-1">
        <h2 id={titleId} class="truncate text-lg font-semibold">{title}</h2>
        {#if subtitle}<p class="truncate text-xs text-text-muted">{subtitle}</p>{/if}
      </div>
      <IconButton label="Close" icon={X} onclick={requestClose} />
    </header>
    {@render banner?.()}
    <div data-drawer-body class="min-h-0 flex-1 overflow-y-auto px-5 py-4">
      {@render children()}
    </div>
    <footer class="shrink-0 border-t border-border bg-surface-raised px-5 py-3">
      {#if confirming}
        <div class="flex items-center gap-2" role="alertdialog" aria-label="Discard changes?">
          <p class="flex-1 text-sm font-semibold">Discard changes?</p>
          <Button size="md" data-keep-editing onclick={() => (confirming = false)}>Keep editing</Button>
          <Button variant="danger" onclick={onclose}>Discard</Button>
        </div>
      {:else}
        <div class="flex items-center justify-end gap-2">
          {@render footer?.()}
        </div>
      {/if}
    </footer>
  </div>
</div>
