<script lang="ts">
  import Modal from './Modal.svelte';
  let { onclose }: { onclose: () => void } = $props();
  const groups: [string, [string, string][]][] = [
    ['Global', [['⌘K / Ctrl K', 'Command palette'], ['g f', 'Fleet'], ['g a', 'Alerts'], ['g r', 'Automation'], ['g p', 'Patches'], ['[', 'Collapse sidebar'], ['?', 'This sheet'], ['Esc', 'Close the top layer']]],
    ['Fleet', [['Arrows', 'Move between tiles'], ['Home / End', 'First / last in client'], ['PgUp / PgDn', 'Previous / next client'], ['Enter', 'Open device drawer'], ['x', 'Toggle selection'], ['a', 'Next tile with an alert'], ['/', 'Filter hostnames'], ['c', 'Client filter'], ['Shift R', 'Run script on selection']]],
    ['Alerts', [['j / k', 'Next / previous'], ['a', 'Acknowledge'], ['r', 'Resolve'], ['Enter', 'Open device'], ['o', 'Focus explanation'], ['x', 'Select'], ['Shift A', 'Acknowledge selected'], ['1 2 3', 'Severity filter'], ['/', 'Search']]],
    ['Automation & Patches', [['n', 'New script'], ['⌘S', 'Save'], ['⌘↵', 'Run'], ['j / k', 'Move in rollouts'], ['s', 'Start rollout'], ['p', 'Pause / resume']]]
  ];
</script>

<Modal title="Keyboard shortcuts" {onclose} width={640}>
  <div class="grid">
    {#each groups as [name, keys] (name)}
      <section>
        <h3 class="label">{name}</h3>
        <dl>
          {#each keys as [k, d] (k)}
            <dt><kbd>{k}</kbd></dt>
            <dd>{d}</dd>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
</Modal>

<style>
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 16px 24px; color: var(--fg); }
  h3 { margin: 0 0 6px; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 4px 12px; margin: 0; align-items: center; }
  dt { text-align: right; }
  dd { margin: 0; color: var(--fg-muted); }
</style>
