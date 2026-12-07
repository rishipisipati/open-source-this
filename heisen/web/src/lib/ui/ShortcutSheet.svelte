<script lang="ts">
  import { ui } from '../state/ui.svelte';
  import Drawer from './Drawer.svelte';
  const groups: [string, [string, string][]][] = [
    [
      'Go to',
      [
        ['g o', 'Overview'],
        ['g t', 'Tests'],
        ['g r', 'Runs'],
        ['g q', 'Quarantine'],
      ],
    ],
    [
      'Everywhere',
      [
        ['?', 'This sheet'],
        ['/', 'Search or filter'],
        ['t', 'Toggle theme'],
        ['Esc', 'Close or blur'],
      ],
    ],
    [
      'Lists',
      [
        ['j / k', 'Next / previous row'],
        ['Enter', 'Open'],
        ['x', 'Select row'],
        ['q', 'Quarantine'],
        ['c', 'Copy SHA (Runs)'],
      ],
    ],
    [
      'Overview',
      [
        ['[ / ]', 'Change window'],
        ['Arrows', 'Move in matrix'],
        ['r', "Open the row's test"],
      ],
    ],
    [
      'Test detail',
      [
        ['q', 'Quarantine or extend'],
        ['e', 'Extend'],
        ['Backspace', 'Back to Tests'],
        ['[ / ]', 'Previous / next test'],
      ],
    ],
    [
      'Quarantine',
      [
        ['e', 'Extend focused'],
        ['r', 'Release focused'],
      ],
    ],
  ];
</script>

<Drawer open={ui.shortcuts} title="Keyboard shortcuts" onclose={() => (ui.shortcuts = false)} width={420}>
  {#snippet subtitle()}Shortcuts are off while you type in a field.{/snippet}
  {#each groups as [g, items] (g)}
    <h3 class="caps mt-4 mb-1 first:mt-0">{g}</h3>
    <dl class="divide-y divide-border">
      {#each items as [k, v] (k)}
        <div class="flex items-center justify-between py-1.5">
          <dt class="text-sm">{v}</dt>
          <dd><kbd class="kbd">{k}</kbd></dd>
        </div>
      {/each}
    </dl>
  {/each}
</Drawer>
