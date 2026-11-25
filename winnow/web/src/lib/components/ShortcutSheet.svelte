<script lang="ts">
  import Modal from './Modal.svelte';
  import Kbd from './Kbd.svelte';
  import { sheet } from '../stores/matter.svelte';
  const GROUPS: [string, [string, string][]][] = [
    ['Anywhere', [['g s / g r / g p / g o / g m', 'Search, Review, Privilege, Productions, Matter'], ['/', 'Search'], ['?', 'This sheet'], ['Esc', 'Close the top layer']]],
    ['Review', [['j / k', 'Next / previous document'], ['r / n', 'Responsive / not responsive'], ['p then a / w', 'Privileged, basis attorney-client / work product'], ['h', 'Hot'], ['f', 'Apply to family'], ['/', 'Write a note (Esc leaves)'], ['t / d / w', 'Thread, diff with pivot, Why'], ['[ / ]', 'Previous / next family tab'], ['Enter', 'Save and next']]],
    ['Search', [['Enter', 'Run'], ['j / k', 'Move between hits'], ['o', 'Open in Review'], ['s', 'Save search']]],
    ['Privilege', [['j / k', 'Move rows'], ['Enter', 'Open document'], ['a / w', 'Confirm attorney-client / work product'], ['x', 'Not privileged']]],
  ];
</script>

<Modal open={sheet.open} title="Keyboard shortcuts" width={640} onclose={() => (sheet.open = false)}>
  <div class="grid max-h-[60vh] grid-cols-2 gap-x-6 gap-y-3 overflow-auto">
    {#each GROUPS as [name, keys] (name)}
      <section>
        <h3 class="u-section-h">{name}</h3>
        <dl class="flex flex-col gap-1 text-sm">
          {#each keys as [k, v] (k)}
            <div class="flex items-baseline gap-2"><dt class="w-32 flex-none"><Kbd>{k}</Kbd></dt><dd class="text-ink-2">{v}</dd></div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
</Modal>
