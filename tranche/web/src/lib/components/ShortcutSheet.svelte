<script lang="ts">
  import Modal from './Modal.svelte';
  import Button from './Button.svelte';
  import { modKey } from '../stores/shortcuts.svelte';

  let { onclose }: { onclose: () => void } = $props();
  const groups: { title: string; rows: [string, string][] }[] = [
    {
      title: 'Global',
      rows: [
        [`${modKey} K`, 'Command palette'],
        ['?', 'This sheet'],
        ['G then O C L S K R E', 'Go to Overview, Cap table, Ledger, Stakeholders, Classes, Rounds, Exit'],
        ['G then W', 'Company switcher'],
        ['T', 'Cycle theme'],
        ['Esc', 'Close the top-most overlay'],
        ['[', 'Collapse the sidebar (outside the cap table)'],
      ],
    },
    {
      title: 'Lists and tables',
      rows: [
        ['N', 'New (transaction, stakeholder, class, scenario)'],
        ['/', 'Focus search'],
        ['J / K', 'Next / previous row'],
        ['Enter or O', 'Open the focused row'],
        ['E', 'Explain the focused number'],
        ['X', 'Toggle row selection'],
      ],
    },
    {
      title: 'Cap table and modeling',
      rows: [
        ['F', 'Fully diluted / outstanding'],
        ['V', 'By stakeholder / by class'],
        ['[ / ]', 'As-of: previous / next transaction date'],
        [`${modKey} S`, 'Save scenario'],
        [`${modKey} Enter`, 'Submit a drawer'],
        ['← → (slider)', 'Step; Shift ×10; Home / End to bounds'],
      ],
    },
  ];
</script>

<Modal title="Keyboard shortcuts" {onclose} width="lg">
  <div class="grid gap-5 text-text sm:grid-cols-2">
    {#each groups as g (g.title)}
      <section>
        <h3 class="caps-label mb-2">{g.title}</h3>
        <dl class="grid gap-1.5 text-sm">
          {#each g.rows as [k, d] (k)}
            <div class="flex items-baseline justify-between gap-3">
              <dt class="text-text-muted">{d}</dt>
              <dd><kbd class="kbd whitespace-nowrap">{k}</kbd></dd>
            </div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  {#snippet actions()}<Button variant="primary" onclick={onclose}>Done</Button>{/snippet}
</Modal>
