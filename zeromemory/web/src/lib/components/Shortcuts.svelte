<script lang="ts">
  import Modal from './Modal.svelte';
  import Button from './Button.svelte';
  import Kbd from './Kbd.svelte';

  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  const GROUPS: { title: string; keys: [string[], string][] }[] = [
    {
      title: 'Anywhere',
      keys: [
        [['g', 'c'], 'Call'],
        [['g', 'p'], 'Personas'],
        [['g', 'v'], 'Voices'],
        [['g', 'w'], 'The Vow'],
        [['g', 'e'], 'Engines'],
        [['t'], 'Cycle theme'],
        [['?'], 'This list'],
      ],
    },
    {
      title: 'Call',
      keys: [
        [['Enter'], 'Call the chosen vessel'],
        [['Esc'], 'Hang up, cancel, or skip the receipt'],
        [['M'], 'Mute or unmute'],
        [['Space'], 'Hold to talk'],
        [['C'], 'Focus captions'],
        [['1-4'], 'Pick a vessel while idle'],
      ],
    },
    {
      title: 'Lists',
      keys: [
        [['n'], 'New vessel (Personas)'],
        [['t'], 'Test call on the focused vessel'],
        [['u'], 'Upload a clip (Voices)'],
        [['F2'], 'Rename the focused voice'],
        [['Delete'], 'Delete the focused voice'],
        [['r'], 'Refresh (The Vow, Engines)'],
        [['p'], 'Run the latency probe (Engines)'],
      ],
    },
  ];
</script>

<Modal {open} title="Keyboard shortcuts" {onclose} width={560}>
  <div class="grid gap-5 sm:grid-cols-2">
    {#each GROUPS as g (g.title)}
      <section class={g.title === 'Lists' ? 'sm:col-span-2' : ''}>
        <h3 class="u-eyebrow mb-2">{g.title}</h3>
        <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5">
          {#each g.keys as [k, what] (what)}
            <dt class="flex gap-1">{#each k as key (key)}<Kbd>{key}</Kbd>{/each}</dt>
            <dd class="text-ink-2">{what}</dd>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  {#snippet footer()}<Button onclick={onclose}>Close</Button>{/snippet}
</Modal>
