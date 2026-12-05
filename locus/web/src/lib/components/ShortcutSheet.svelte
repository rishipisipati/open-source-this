<script lang="ts">
  import Modal from './Modal.svelte';
  import Kbd from './Kbd.svelte';
  import Button from './Button.svelte';

  let { open, onclose }: { open: boolean; onclose: () => void } = $props();
  const GROUPS: [string, [string, string][]][] = [
    ['Anywhere', [['Ctrl K', 'Command palette'], ['?', 'This sheet'], ['g then l', 'Library'], ['t', 'Cycle theme']]],
    [
      'Expressions',
      [['Enter', 'Add a row below'], ['Up / Down', 'Move between rows'], ['Alt Up / Down', 'Reorder'], ['Del', 'Delete an empty row'], ['Tab', 'Apply the suggested fix'], ['Esc', 'Go to the canvas'], ['Ctrl Z', 'Undo'], ['Ctrl S', 'Snapshot']],
    ],
    ['Canvas', [['Arrows', 'Pan (Shift: further)'], ['+ / -', 'Zoom'], ['0 or Home', 'Reset view'], ['T', 'Trace a curve'], ['Tab', 'Next point of interest'], ['Alt D', 'Toggle description']]],
  ];
</script>

<Modal {open} title="Keyboard shortcuts" {onclose} width={520}>
  <div class="grid gap-4 sm:grid-cols-2">
    {#each GROUPS as [name, keys] (name)}
      <section>
        <h3 class="u-section-h mt-0">{name}</h3>
        <dl class="grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-1.5">
          {#each keys as [k, d] (k)}
            <dt><Kbd>{k}</Kbd></dt>
            <dd class="text-ink-2">{d}</dd>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  {#snippet footer()}<Button variant="primary" onclick={onclose}>Done</Button>{/snippet}
</Modal>
