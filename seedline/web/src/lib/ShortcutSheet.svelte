<script lang="ts">
  import Modal from './components/Modal.svelte';
  import Button from './components/Button.svelte';
  import Kbd from './components/Kbd.svelte';
  import { ui } from './stores/ui.svelte';

  const groups: { title: string; items: [string[], string][] }[] = [
    { title: 'Go to', items: [[['g', 'o'], 'Overview'], [['g', 'r'], 'Requests'], [['g', 'u'], 'Rules'], [['g', 'c'], 'Creators'], [['g', 'm'], 'Outreach'], [['/'], 'Search this screen'], [['?'], 'This sheet']] },
    { title: 'Overview', items: [[['s'], 'Advance simulator 1 day'], [['t'], 'Toggle chart 30/90 days']] },
    { title: 'Requests', items: [[['j', 'k'], 'Next / previous'], [['a'], 'Approve'], [['r'], 'Reject'], [['x'], 'Select'], [['⇧', 'x'], 'Select range'], [['e'], 'Explain'], [['u'], 'Undo last'], [['↵'], 'Open creator']] },
    { title: 'Rules', items: [[['n'], 'New rule'], [['c'], 'Add condition'], [['⌥', '↑/↓'], 'Reorder'], [['F2'], 'Rename'], [['h'], 'History'], [['⌘', '↵'], 'Publish'], [['⌘', 'z'], 'Undo edit']] },
    { title: 'Creators', items: [[['j', 'k'], 'Move'], [['↵'], 'Open drawer'], [['[', ']'], 'Previous / next creator'], [['1-5'], 'Drawer tabs'], [['t'], 'Add tag'], [['n'], 'Focus note']] },
    { title: 'Outreach', items: [[['n'], 'New campaign'], [['⌘', '↵'], 'Launch'], [['p'], 'Pause / resume'], [['[', ']'], 'Preview creator']] },
  ];
</script>

<Modal title="Keyboard shortcuts" width="max-w-[44rem]" onclose={() => (ui.shortcutsOpen = false)}>
  <div class="grid grid-cols-2 gap-x-8 gap-y-4 sm:grid-cols-3">
    {#each groups as g (g.title)}
      <section>
        <h3 class="label mb-1.5">{g.title}</h3>
        <dl class="flex flex-col gap-1">
          {#each g.items as [keys, what] (what)}
            <div class="flex items-center justify-between gap-2 text-sm"><dt class="text-fg-muted">{what}</dt><dd><Kbd keys={keys} /></dd></div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  {#snippet footer()}<Button data-autofocus onclick={() => (ui.shortcutsOpen = false)}>Close</Button>{/snippet}
</Modal>
