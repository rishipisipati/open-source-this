<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { trapFocus } from '../focus';
  import { pushOverlay, prefersReducedMotion } from '../ui.svelte';

  interface Props {
    open: boolean;
    title: string;
    onclose: () => void;
    children: Snippet;
    actions: Snippet;
    width?: number;
    onkeydown?: (e: KeyboardEvent) => void;
  }
  let { open, title, onclose, children, actions, width = 440, onkeydown }: Props = $props();
  const uid = $props.id();
  const id = 'modal-' + uid;
  const dur = prefersReducedMotion() ? 0 : 120;
  $effect(() => {
    if (!open) return;
    return pushOverlay();
  });
</script>

{#if open}
  <div class="fixed inset-0 z-50 flex items-center justify-center p-4">
    <div class="absolute inset-0 bg-[var(--scrim)]" transition:fade={{ duration: dur }} onclick={onclose} aria-hidden="true"></div>
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="{id}-title"
      aria-describedby="{id}-body"
      tabindex="-1"
      class="relative w-full rounded-lg border border-border bg-surface p-5 shadow-lg"
      style="max-width: {width}px"
      transition:scale={{ duration: dur, start: 0.97 }}
      use:trapFocus
      onkeydown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          e.stopPropagation();
          onclose();
          return;
        }
        onkeydown?.(e);
      }}
    >
      <h2 id="{id}-title" class="font-display text-xl font-semibold text-fg">{title}</h2>
      <div id="{id}-body" class="mt-2 text-base text-fg-muted">{@render children()}</div>
      <div class="mt-5 flex justify-end gap-2">{@render actions()}</div>
    </div>
  </div>
{/if}
