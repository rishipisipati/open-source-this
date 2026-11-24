<script lang="ts">
  import Modal from './Modal.svelte';
  import Kbd from './Kbd.svelte';
  import Button from './Button.svelte';
  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  const groups: { title: string; items: [string[], string][] }[] = [
    {
      title: 'Anywhere',
      items: [
        [['g', 'i'], 'Inventory'],
        [['g', 'b'], 'Best Buy'],
        [['g', 'd'], 'Dispatch'],
        [['g', 'l'], 'Loads'],
        [['g', 's'], 'Setup'],
        [['/'], 'Focus search'],
        [['t'], 'Toggle theme'],
        [['?'], 'This sheet'],
      ],
    },
    {
      title: 'Dispatch Board',
      items: [
        [['Enter'], 'Pick up / commit'],
        [['←', '→'], '15 min'],
        [['Shift', '←/→'], '1 h'],
        [['↑', '↓'], 'Lane'],
        [['Esc'], 'Cancel'],
        [['Delete'], 'Unassign'],
      ],
    },
    {
      title: 'Tables',
      items: [
        [['↑', '↓'], 'Move row'],
        [['Enter'], 'Open drawer'],
        [['a'], 'Advance load (Loads)'],
        [['c'], 'Create load (Best Buy)'],
        [['[', ']'], 'Product (Best Buy)'],
        [['+'], 'Step 1 h (Setup)'],
      ],
    },
  ];
</script>

<Modal {open} title="Keyboard shortcuts" {onclose} width={640}>
  <div class="grid grid-cols-3 gap-6">
    {#each groups as g (g.title)}
      <section>
        <h3 class="u-section-h mt-1">{g.title}</h3>
        <ul class="flex flex-col gap-1.5">
          {#each g.items as [keys, what] (what)}
            <li class="flex items-center justify-between gap-2 text-ink">
              <span>{what}</span>
              <span class="flex gap-1">{#each keys as k (k)}<Kbd>{k}</Kbd>{/each}</span>
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  </div>
  {#snippet footer()}<Button variant="primary" onclick={onclose}>Done</Button>{/snippet}
</Modal>
