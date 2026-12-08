<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  interface Props {
    open: boolean;
    title: string;
    variant?: 'modal' | 'drawer';
    /** CSS selector inside the dialog to focus first; defaults to the first control. */
    initialFocus?: string;
    onclose?: () => void;
    children: Snippet;
    footer?: Snippet;
  }
  let { open = $bindable(false), title, variant = 'modal', initialFocus, onclose, children, footer }: Props = $props();

  let dialog: HTMLDialogElement | undefined = $state();
  let opener: HTMLElement | null = null;
  const titleId = `dlg-${Math.random().toString(36).slice(2, 9)}`;

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) {
      opener = document.activeElement as HTMLElement | null;
      dialog.showModal();
      const sel = initialFocus ?? 'button:not([data-close]), [href], input, select, textarea, [tabindex]:not([tabindex="-1"])';
      const target = dialog.querySelector<HTMLElement>(sel) ?? dialog.querySelector<HTMLElement>('[data-close]');
      target?.focus();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  });

  function closed() {
    open = false;
    onclose?.();
    const o = opener;
    opener = null;
    if (o && document.contains(o)) o.focus();
  }
  function backdrop(e: MouseEvent) {
    if (e.target === dialog) dialog?.close();
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby={titleId}
  aria-modal="true"
  onclose={closed}
  onclick={backdrop}
  class="fl-dialog m-0 max-h-none max-w-none bg-transparent p-0 text-fg backdrop:bg-scrim
    {variant === 'drawer' ? 'fl-drawer ml-auto h-dvh w-full max-w-[420px]' : 'm-auto w-[calc(100%-32px)] max-w-[480px]'}"
>
  <div
    class="flex flex-col bg-surface shadow-3 {variant === 'drawer'
      ? 'h-full border-l border-line p-6'
      : 'rounded-xl border border-line p-6'}"
  >
    <div class="mb-4 flex items-start justify-between gap-4">
      <h2 id={titleId} class="text-lg font-semibold">{title}</h2>
      <button
        type="button"
        data-close
        class="-m-1.5 rounded-md p-1.5 text-muted hover:bg-surface-2 hover:text-fg"
        aria-label="Close"
        onclick={() => dialog?.close()}
      >
        <Icon name="x" size={18} />
      </button>
    </div>
    <div class="min-h-0 flex-1 overflow-auto">{@render children()}</div>
    {#if footer}
      <div class="mt-6 flex flex-wrap justify-end gap-2">{@render footer()}</div>
    {/if}
  </div>
</dialog>
