<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onDestroy } from 'svelte';
  import { layers } from '../stores/layers.svelte';
  import { trap } from '../focus';
  /** Anchored floating panel. Positioned under `anchor` (fixed), flips up when no room. */
  let { anchor, onclose, label, children, width = 320, dialog = true }: { anchor: HTMLElement; onclose: () => void; label: string; children: Snippet; width?: number; dialog?: boolean } = $props();
  const layer = layers.open();
  onDestroy(() => layers.close(layer));
  let panel: HTMLDivElement | undefined = $state();
  let pos = $state({ top: 0, left: 0 });
  $effect(() => {
    const r = anchor.getBoundingClientRect();
    const h = panel?.offsetHeight ?? 200;
    let top = r.bottom + 6;
    if (top + h > innerHeight - 8) top = Math.max(8, r.top - h - 6);
    const left = Math.min(Math.max(8, r.left), innerWidth - width - 8);
    pos = { top, left };
  });
  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape' && layers.isTop(layer)) {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }
  function ondown(e: PointerEvent) {
    if (!layers.isTop(layer)) return;
    const t = e.target as Node;
    if (panel && !panel.contains(t) && !anchor.contains(t)) onclose();
  }
</script>

<svelte:window onkeydown={onkey} onpointerdown={ondown} />
<div
  bind:this={panel}
  role={dialog ? 'dialog' : undefined}
  aria-label={label}
  class="fixed z-50 rounded-md border border-border bg-raised p-3 text-sm shadow-md"
  style="top:{pos.top}px;left:{pos.left}px;width:{width}px"
  use:trap
>
  {@render children()}
</div>
