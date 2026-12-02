<script lang="ts">
  import type { Snippet } from 'svelte';
  import { useKeys } from '../stores/keys.svelte';

  let {
    title,
    onclose,
    children,
    footer,
    width = 'max-w-[28rem]',
  }: { title: string; onclose: () => void; children: Snippet; footer?: Snippet; width?: string } = $props();

  let panel: HTMLDivElement | null = $state(null);
  const titleId = `modal-${Math.random().toString(36).slice(2, 8)}`;
  const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;

  useKeys(() => ({ escape: () => onclose() }), { modal: true });

  $effect(() => {
    // First focus = the element marked data-autofocus (least destructive action), else the first focusable.
    const target =
      panel?.querySelector<HTMLElement>('[data-autofocus]') ?? focusables()[0] ?? panel ?? null;
    target?.focus();
    return () => previous?.focus();
  });

  function focusables(): HTMLElement[] {
    if (!panel) return [];
    return [
      ...panel.querySelectorAll<HTMLElement>(
        'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
      ),
    ].filter((el) => !el.hasAttribute('disabled'));
  }
  function trap(e: KeyboardEvent) {
    if (e.key !== 'Tab') return;
    const els = focusables();
    if (!els.length) return;
    const first = els[0]!;
    const last = els[els.length - 1]!;
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }
</script>

<div class="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4">
  <button type="button" class="absolute inset-0 cursor-default" tabindex="-1" aria-label="Close dialog" onclick={onclose}></button>
  <div
    bind:this={panel}
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    tabindex="-1"
    onkeydown={trap}
    class="relative w-full {width} rounded-lg border border-border bg-surface-raised shadow-lg"
  >
    <h2 id={titleId} class="px-5 pt-4 pb-2 text-lg font-semibold">{title}</h2>
    <div class="px-5 pb-4">{@render children()}</div>
    {#if footer}
      <div class="flex justify-end gap-2 border-t border-border px-5 py-3">{@render footer()}</div>
    {/if}
  </div>
</div>
