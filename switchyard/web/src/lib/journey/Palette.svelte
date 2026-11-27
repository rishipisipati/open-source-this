<script lang="ts">
  // "Add step" palette: drag a row onto the canvas, or activate it to add at the viewport centre.
  import type { NodeType } from '../api/types';
  import Kbd from '../components/Kbd.svelte';
  import { NODE_TYPES } from './graph';
  import NodeIcon from './NodeIcon.svelte';

  let { onadd, disabled = false }: { onadd: (t: NodeType) => void; disabled?: boolean } = $props();
</script>

<aside class="flex w-40 shrink-0 flex-col border-r border-line bg-surface px-2.5 py-3" aria-labelledby="palette-h">
  <h2 id="palette-h" class="u-section-h mt-0 px-1">Add step</h2>
  <ul class="flex flex-col gap-1.5">
    {#each NODE_TYPES as m (m.type)}
      <li>
        <button
          type="button"
          class="flex w-full items-center gap-2 rounded-md border border-line bg-surface px-2 py-1.5 text-left text-sm hover:bg-surface-2 disabled:opacity-50"
          draggable={!disabled}
          {disabled}
          aria-keyshortcuts={m.key.toUpperCase()}
          ondragstart={(e) => {
            e.dataTransfer?.setData('application/x-switchyard-step', m.type);
            if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy';
          }}
          onclick={() => onadd(m.type)}
        >
          <NodeIcon type={m.type} size={20} />
          <span class="flex-1">{m.label}</span>
          <Kbd>{m.key.toUpperCase()}</Kbd>
        </button>
      </li>
    {/each}
  </ul>
  <p class="mt-auto px-1 pt-4 text-xs text-ink-3">Drag onto the canvas, or press A to search.</p>
</aside>
