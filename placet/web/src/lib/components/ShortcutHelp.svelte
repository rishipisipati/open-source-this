<script lang="ts">
  import Modal from './Modal.svelte';
  import Kbd from './Kbd.svelte';
  import { GLOBAL, SCREEN, type Shortcut } from '../shortcuts';

  let { open, route, label, onclose }: { open: boolean; route: string | null; label: string; onclose: () => void } = $props();
  const screen = $derived(route ? (SCREEN[route] ?? []) : []);
</script>

{#snippet list(items: Shortcut[])}
  <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2">
    {#each items as [keys, what] (what)}
      <dt class="flex gap-1">{#each keys as k (k)}<Kbd>{k}</Kbd>{/each}</dt>
      <dd class="text-ink">{what}</dd>
    {/each}
  </dl>
{/snippet}

<Modal {open} title="Keyboard shortcuts" {onclose} width={460}>
  {#if screen.length}
    <h3 class="u-section-h">{label}</h3>
    {@render list(screen)}
  {/if}
  <h3 class="u-section-h">Everywhere</h3>
  {@render list(GLOBAL)}
  <p class="mt-3 text-xs text-ink-3">Shortcuts are off while you type in a field.</p>
</Modal>
