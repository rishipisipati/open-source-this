<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fly, fade } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { trapFocus } from '../focus';
  import { pushOverlay, prefersReducedMotion } from '../ui.svelte';
  import IconButton from './IconButton.svelte';

  interface Props {
    open: boolean;
    title: string;
    subtitle?: Snippet;
    width?: number;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    headerActions?: Snippet;
    testid?: string;
  }
  let { open, title, subtitle, width = 480, onclose, children, footer, headerActions, testid }: Props = $props();
  const uid = $props.id();
  const id = 'drawer-' + uid;
  const dur = prefersReducedMotion() ? 0 : 160;

  $effect(() => {
    if (!open) return;
    const pop = pushOverlay();
    return pop;
  });
</script>

{#if open}
  <div class="fixed inset-0 z-40" data-testid={testid}>
    <div class="absolute inset-0 bg-[var(--scrim)]" transition:fade={{ duration: dur }} onclick={onclose} aria-hidden="true"></div>
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="{id}-title"
      tabindex="-1"
      class="absolute top-0 right-0 flex h-full max-w-full flex-col border-l border-border bg-surface shadow-lg"
      style="width: {width}px"
      transition:fly={{ x: 40, duration: dur, easing: cubicOut }}
      use:trapFocus
      onkeydown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          e.stopPropagation();
          onclose();
        }
      }}
    >
      <header class="flex items-start gap-3 border-b border-border px-5 py-3.5">
        <div class="min-w-0 flex-1">
          <h2 id="{id}-title" class="truncate text-lg font-semibold text-fg">{title}</h2>
          {#if subtitle}<div class="mt-0.5 text-xs text-fg-muted">{@render subtitle()}</div>{/if}
        </div>
        {#if headerActions}{@render headerActions()}{/if}
        <IconButton icon="x" label="Close" onclick={onclose} />
      </header>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 py-4">{@render children()}</div>
      {#if footer}
        <footer class="flex items-center gap-2 border-t border-border bg-surface px-5 py-3">{@render footer()}</footer>
      {/if}
    </div>
  </div>
{/if}
