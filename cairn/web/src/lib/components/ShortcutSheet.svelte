<script lang="ts">
  import Modal from './Modal.svelte';
  let { onclose }: { onclose: () => void } = $props();
  const groups: { title: string; keys: [string, string][] }[] = [
    { title: 'Anywhere', keys: [['g c', 'Class overview'], ['g b', 'Item bank'], ['g s', 'Settings'], ['/', 'Focus search or filter'], ['?', 'This sheet'], ['Esc', 'Close drawer, dialog or trace']] },
    { title: 'Tables', keys: [['j / ↓', 'Next row'], ['k / ↑', 'Previous row'], ['Enter', 'Open'], ['1–4', 'Toggle tier filter (class)'], ['w', 'Next window (class)'], ['f', 'Focus filters (item bank)']] },
    { title: 'Student', keys: [['n', 'Start screening'], ['p', 'Start probe']] },
    { title: 'Test', keys: [['1–4', 'Choose an answer'], ['Enter', 'Next'], ['t', 'Ability trace'], ['p', 'Pause'], ['s', 'Simulate one step'], ['r', 'Run or pause simulation']] },
    { title: 'Settings', keys: [['Ctrl/⌘ S', 'Save'], ['Esc', 'Discard changes']] },
  ];
</script>

<Modal title="Keyboard shortcuts" {onclose} width="max-w-2xl">
  <div class="grid gap-6 sm:grid-cols-2">
    {#each groups as g (g.title)}
      <section>
        <h3 class="eyebrow mb-2">{g.title}</h3>
        <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5 text-sm">
          {#each g.keys as [k, d] (k)}
            <dt><kbd class="kbd">{k}</kbd></dt>
            <dd>{d}</dd>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
</Modal>
