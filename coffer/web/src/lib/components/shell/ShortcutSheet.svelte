<script lang="ts">
  import Modal from '../ui/Modal.svelte';
  import Button from '../ui/Button.svelte';
  import Kbd from '../ui/Kbd.svelte';
  import { modKey } from '../../format';

  let { onclose }: { onclose: () => void } = $props();
  const groups: { name: string; keys: [string, string][] }[] = [
    { name: 'Everywhere', keys: [['/', 'Search files and text'], ['g f', 'Go to Files'], ['g r', 'Go to Reach'], ['g a', 'Go to Agents'], ['g l', 'Go to Audit'], ['g p', 'Go to Policy'], ['?', 'Show shortcuts'], ['Esc', 'Close the top layer or exit view as']] },
    { name: 'Files', keys: [['↑ ↓', 'Move between rows'], ['← →', 'Collapse or expand the tree'], ['Enter', 'Open details'], ['Space', 'Select row'], ['n', 'New folder'], ['u', 'Upload'], ['r / F2', 'Rename'], ['Del', 'Move to trash'], ['s', 'Share'], ['l', 'Label'], ['Shift S', 'Cycle sort'], ['Backspace', 'Parent folder']] },
    { name: 'Reach', keys: [['[ ]', 'Previous or next principal'], ['Space', 'Pick up a principal'], ['Arrows', 'Move between tiles'], ['Enter', 'Trace, or preview the picked grant'], ['g Enter', 'Grant on the tile'], ['.', 'Drill into a folder'], ['Backspace', 'Up one level'], [`${modKey} Enter`, 'Commit grant'], ['Esc', 'Cancel preview']] },
    { name: 'Agents', keys: [['n', 'New agent'], ['/', 'Focus the query'], [`${modKey} Enter`, 'Run query'], ['c', 'Copy curl snippet']] },
    { name: 'Audit', keys: [['↑ ↓', 'Move between events'], ['Enter', 'Open details'], ['f', 'Focus filters']] },
    { name: 'Policy', keys: [['Arrows', 'Move between rule cells'], ['Space', 'Toggle rule'], [`${modKey} S`, 'Save pending rules'], ['s', 'Scan now (Sources focused)']] },
  ];
</script>

<Modal title="Keyboard shortcuts" {onclose} wide>
  <div class="grid grid-cols-2 gap-x-6 gap-y-4">
    {#each groups as g (g.name)}
      <section>
        <h3 class="mb-1 text-xs font-semibold text-muted">{g.name}</h3>
        <dl class="flex flex-col">
          {#each g.keys as [k, d] (k)}
            <div class="flex h-7 items-center justify-between gap-3 border-b border-line text-sm">
              <dt class="text-ink">{d}</dt>
              <dd><Kbd keys={k} /></dd>
            </div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  {#snippet footer()}<Button variant="primary" data-cancel onclick={onclose}>Done</Button>{/snippet}
</Modal>
