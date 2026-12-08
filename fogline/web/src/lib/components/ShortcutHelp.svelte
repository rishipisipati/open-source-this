<script lang="ts">
  import { help } from '../stores/shortcuts.svelte';
  import Modal from './Modal.svelte';

  const groups: { title: string; keys: [string, string][] }[] = [
    { title: 'Anywhere', keys: [['g l / g m / g t / g s', 'Go to Live, Matches, Trends, Setup'], ['?', 'Show this help']] },
    {
      title: 'Match review',
      keys: [
        ['← →', 'Move 1 second'],
        ['Shift + ← →', 'Move 10 seconds'],
        ['Alt + ← →', 'Move 60 seconds'],
        ['Home / End', 'Start or end of the game'],
        ['[ ]', 'Previous or next moment'],
        ['j / k', 'Next or previous moment in the list'],
        ['Enter', 'Jump to the selected moment'],
        ['Esc', 'Clear the selection'],
      ],
    },
    {
      title: 'Matches',
      keys: [
        ['j / k', 'Move the cursor'],
        ['Enter', 'Open the match'],
        ['/', 'Focus the hero filter'],
        ['w / l', 'Show wins or losses'],
        ['x', 'Delete the match under the cursor'],
      ],
    },
    { title: 'Live', keys: [['r', 'Pause or resume chart follow']] },
    { title: 'Trends', keys: [['h / n', 'Focus hero or range'], ['← →', 'Move between points of a focused chart']] },
    { title: 'Setup', keys: [['c', 'Copy the config while the code block is focused']] },
  ];
</script>

<Modal bind:open={help.open} title="Keyboard shortcuts">
  <div class="flex flex-col gap-5">
    {#each groups as g (g.title)}
      <section>
        <h3 class="label mb-2">{g.title}</h3>
        <dl class="grid grid-cols-[minmax(0,auto)_1fr] gap-x-4 gap-y-1.5 text-sm">
          {#each g.keys as [k, d] (k)}
            <dt><kbd class="rounded-sm border border-line bg-surface-2 px-1.5 py-0.5 text-xs">{k}</kbd></dt>
            <dd class="text-muted">{d}</dd>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
</Modal>
