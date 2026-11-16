<script lang="ts">
  import Modal from '../ui/Modal.svelte';
  import Button from '../ui/Button.svelte';
  let { onclose }: { onclose: () => void } = $props();
  const groups = [
    { title: 'Global', items: [['Ctrl/⌘ K', 'Command palette'], ['/', 'Focus search'], ['g o / g p / g g / g a / g l', 'Overview, People, Groups, Apps, Policies'], ['?', 'This sheet'], ['Esc', 'Close the topmost layer']] },
    { title: 'Lists', items: [['j / k', 'Move between rows'], ['Enter', 'Open'], ['x', 'Select row'], ['n', 'New item']] },
    { title: 'Policy Studio', items: [['Alt ↑ / Alt ↓', 'Move rule'], ['n', 'Add rule'], ['e', 'Toggle rule'], ['F2', 'Rename rule'], ['Delete', 'Remove rule'], ['Ctrl/⌘ Z', 'Undo last edit'], ['Ctrl/⌘ Enter', 'Publish'], ['c', 'Show only changed'], ['s', 'Focus simulator user']] },
  ];
</script>

<Modal title="Keyboard shortcuts" {onclose} width={560}>
  <div class="grid gap-4 sm:grid-cols-2">
    {#each groups as g (g.title)}
      <section>
        <h3 class="section-title mb-2">{g.title}</h3>
        <dl class="space-y-1">
          {#each g.items as [k, v] (k)}
            <div class="flex justify-between gap-3"><dt><kbd class="kbd">{k}</kbd></dt><dd class="text-right text-muted">{v}</dd></div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  {#snippet footer()}<Button variant="primary" onclick={onclose}>Done</Button>{/snippet}
</Modal>
