<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onDestroy } from 'svelte';
  import { layers } from '../stores/layers.svelte';
  import { trap } from '../focus';
  let {
    title,
    onclose,
    width = 480,
    alert = false,
    initial,
    children,
    footer,
  }: { title: string; onclose: () => void; width?: number; alert?: boolean; initial?: string; children: Snippet; footer?: Snippet } = $props();
  const layer = layers.open();
  onDestroy(() => layers.close(layer));
  const tid = `modal-${layer}`;
  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape' && layers.isTop(layer)) {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onkey} />
<div class="fixed inset-0 z-50 flex items-start justify-center overflow-y-auto bg-scrim p-4 pt-[12vh]">
  <div class="absolute inset-0" aria-hidden="true" onclick={onclose}></div>
  <div
    role={alert ? 'alertdialog' : 'dialog'}
    aria-modal="true"
    aria-labelledby={tid}
    class="relative w-full rounded-lg border border-border bg-surface shadow-lg"
    style="max-width:{width}px"
    use:trap={{ initial }}
  >
    <h2 id={tid} class="px-5 pt-5 text-base font-semibold">{title}</h2>
    <div class="px-5 py-3 text-sm">{@render children()}</div>
    {#if footer}<div class="flex justify-end gap-2 px-5 pb-5 pt-2">{@render footer()}</div>{/if}
  </div>
</div>
