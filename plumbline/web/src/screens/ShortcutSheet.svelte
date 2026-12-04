<script lang="ts">
  import { ui, modKey } from '../lib/ui.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Button from '../lib/components/Button.svelte';
  import Kbd from '../lib/components/Kbd.svelte';

  const groups: { title: string; keys: [string[], string][] }[] = [
    {
      title: 'Everywhere',
      keys: [
        [['g', 'i'], 'Go to Items'],
        [['g', 'f'], 'Go to Forms'],
        [['g', 's'], 'Go to Sittings'],
        [['g', 'r'], 'Go to Results'],
        [['/'], 'Focus search'],
        [['?'], 'This sheet'],
        [['Esc'], 'Close panel'],
        [['e'], 'Explain focused stat'],
      ],
    },
    {
      title: 'Items',
      keys: [
        [['j', 'k'], 'Next / previous row'],
        [['Enter'], 'Open editor'],
        [['n'], 'New item'],
        [[modKey, 'Enter'], 'Save item'],
        [['1-4'], 'Set key (options focused)'],
      ],
    },
    {
      title: 'Form builder',
      keys: [
        [['j', 'k'], 'Move in bank / form'],
        [['a'], 'Add bank item'],
        [['x'], 'Remove form item'],
        [['Alt', '↑↓'], 'Reorder'],
        [['[', ']'], 'Previous / next pane'],
        [['⇧', 'A'], 'Auto-fill'],
        [['u'], 'Undo'],
        [[modKey, '⇧', 'P'], 'Publish'],
      ],
    },
    {
      title: 'Sittings and Results',
      keys: [
        [['n'], 'Add candidate'],
        [['x'], 'Remove candidate'],
        [['c'], 'Copy access code'],
        [['s'], 'Send item to review'],
      ],
    },
  ];
</script>

<Modal open={ui.shortcutsOpen} title="Keyboard shortcuts" onclose={() => (ui.shortcutsOpen = false)} width={720}>
  <div class="grid grid-cols-1 gap-x-8 gap-y-4 sm:grid-cols-2">
    {#each groups as g (g.title)}
      <section>
        <h3 class="caps mb-1.5">{g.title}</h3>
        <dl class="flex flex-col gap-1">
          {#each g.keys as [keys, label] (label)}
            <div class="flex items-center justify-between gap-3 text-sm">
              <dt class="text-fg">{label}</dt>
              <dd class="flex gap-1">{#each keys as k (k)}<Kbd>{k}</Kbd>{/each}</dd>
            </div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  {#snippet actions()}<Button data-autofocus onclick={() => (ui.shortcutsOpen = false)}>Close</Button>{/snippet}
</Modal>
