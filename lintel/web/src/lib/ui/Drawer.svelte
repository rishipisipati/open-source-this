<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onDestroy } from 'svelte';
  import { layers } from '../stores/layers.svelte';
  import { trap } from '../focus';
  import Icon from './Icon.svelte';
  let {
    title,
    subtitle,
    onclose,
    header,
    children,
    footer,
    width = 480,
  }: { title: string; subtitle?: string; onclose: () => void; header?: Snippet; children: Snippet; footer?: Snippet; width?: number } = $props();
  const layer = layers.open();
  onDestroy(() => layers.close(layer));
  const tid = `drawer-${layer}`;
  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape' && layers.isTop(layer)) {
      e.preventDefault();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onkey} />
<div class="fixed inset-0 z-40 bg-scrim" aria-hidden="true" onclick={onclose}></div>
<div
  role="dialog"
  aria-modal="true"
  aria-labelledby={tid}
  class="fixed inset-y-0 right-0 z-40 flex w-full flex-col rounded-l-lg border-l border-border bg-surface shadow-lg"
  style="max-width:{width}px"
  use:trap={{ initial: '[data-drawer-close]' }}
>
  <header class="flex items-center gap-3 border-b border-border px-5 py-4">
    {@render header?.()}
    <div class="min-w-0 flex-1">
      <h2 id={tid} class="truncate text-base font-semibold">{title}</h2>
      {#if subtitle}<p class="truncate text-xs text-muted">{subtitle}</p>{/if}
    </div>
    <button data-drawer-close type="button" class="rounded-sm p-1.5 text-muted hover:bg-sunken" aria-label="Close" title="Close (Esc)" onclick={onclose}><Icon name="x" /></button>
  </header>
  <div class="min-h-0 flex-1 overflow-y-auto">{@render children()}</div>
  {#if footer}<footer class="flex justify-end gap-2 border-t border-border px-5 py-3">{@render footer()}</footer>{/if}
</div>
