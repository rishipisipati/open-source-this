<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import Kbd from '../components/Kbd.svelte';
  let { open, onclose, hotkeys = [] }: { open: boolean; onclose: () => void; hotkeys?: { key: string; name: string }[] } = $props();
  const rows: [string, string][] = [
    ['Space / K', 'Play / pause'],
    ['J / L', 'Rewind / forward (press again: 2x, 4x)'],
    [', / .', 'Back / forward one frame'],
    ['Shift+, / Shift+.', 'Back / forward 5 s'],
    ['[ / ]', 'Previous / next instance'],
    ['Home / End', 'Start / end'],
    ['Tab', 'Into the timeline; arrows move between bars'],
    ['Shift+Left/Right', 'Trim end by a frame (Alt: start, Ctrl: 1 s)'],
    ['Enter', 'Play selected instance'],
    ['Delete', 'Delete selected instance'],
    ['+ / -', 'Zoom timeline'],
    ['Ctrl+Z', 'Undo last create, delete or trim'],
    ['G then A', 'Go to Analyze'],
  ];
</script>

<Modal {open} title="Keyboard shortcuts" {onclose} width={560}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (scrollable region must be focusable) -->
  <div tabindex="0" role="region" aria-label="Shortcut list" class="grid max-h-[60vh] grid-cols-2 gap-x-6 gap-y-1 overflow-auto">
    <dl class="contents">
      {#each rows as [k, d] (k)}
        <dt><Kbd>{k}</Kbd></dt>
        <dd class="text-ink-2">{d}</dd>
      {/each}
      {#each hotkeys as h (h.key)}
        <dt><Kbd>{h.key}</Kbd></dt>
        <dd class="text-ink-2">{h.name}</dd>
      {/each}
    </dl>
  </div>
</Modal>
