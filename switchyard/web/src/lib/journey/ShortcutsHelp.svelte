<script lang="ts">
  // "?" opens the keyboard shortcut list (global).
  import Button from '../components/Button.svelte';
  import Kbd from '../components/Kbd.svelte';
  import Modal from '../components/Modal.svelte';
  import { isTyping } from '../components/rowNav';

  let open = $state(false);
  const GROUPS: [string, [string, string][]][] = [
    ['Anywhere', [['g j / s / m / p', 'Go to Journeys, Segments, Messages, Profiles'], ['n', 'New journey, segment or template'], ['/', 'Search the table'], ['t', 'Cycle theme (outside the canvas)'], ['?', 'This list']]],
    ['Journey canvas', [['A', 'Add step (search)'], ['E M D S W H X', 'Add that step type'], ['Del', 'Delete selection'], ['Ctrl/⌘ Z, Ctrl/⌘ Shift Z', 'Undo, redo'], ['F', 'Fit to view'], ['Space + drag', 'Pan'], ['Arrows (Shift)', 'Nudge 8 px (32 px)'], ['Enter', 'Edit step'], ['C', 'Connect output'], ['L', 'Canvas / list view'], ['T', "Profile's trace"], ['Esc', 'Deselect / close']]],
  ];
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== '?' || e.defaultPrevented || e.metaKey || e.ctrlKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    e.preventDefault();
    open = true;
  }
</script>

<svelte:window {onkeydown} />

<Modal open={open} title="Keyboard shortcuts" width={520} onclose={() => (open = false)}>
  {#each GROUPS as [g, keys] (g)}
    <h3 class="u-section-h">{g}</h3>
    <dl class="grid grid-cols-[180px_1fr] gap-x-3 gap-y-1">
      {#each keys as [k, d] (k)}<dt><Kbd>{k}</Kbd></dt><dd class="text-ink">{d}</dd>{/each}
    </dl>
  {/each}
  {#snippet footer()}<Button onclick={() => (open = false)}>Close</Button>{/snippet}
</Modal>
