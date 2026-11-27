<script lang="ts">
  // Key A: filterable list of step types; Enter inserts the step connected after the selection.
  import { tick } from 'svelte';
  import type { NodeType } from '../api/types';
  import { NODE_TYPES } from './graph';
  import NodeIcon from './NodeIcon.svelte';

  let { open, after, onpick, onclose }: { open: boolean; after: string | null; onpick: (t: NodeType) => void; onclose: () => void } = $props();
  let q = $state('');
  let active = $state(0);
  let input: HTMLInputElement | null = $state(null);
  const items = $derived(NODE_TYPES.filter((m) => m.label.toLowerCase().includes(q.trim().toLowerCase())));

  $effect(() => {
    if (open) {
      q = '';
      active = 0;
      const prev = document.activeElement as HTMLElement | null;
      void tick().then(() => input?.focus());
      return () => {
        if (prev && document.contains(prev)) prev.focus();
      };
    }
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') { e.preventDefault(); active = Math.min(items.length - 1, active + 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); active = Math.max(0, active - 1); }
    else if (e.key === 'Enter') { e.preventDefault(); const m = items[active]; if (m) onpick(m.type); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); onclose(); }
  }
</script>

{#if open}
  <div class="absolute left-1/2 top-16 z-40 w-72 -translate-x-1/2 rounded-lg border border-line bg-surface p-2 shadow-[var(--shadow-3)]" role="dialog" aria-label="Add step">
    <input
      bind:this={input}
      bind:value={q}
      class="u-input w-full"
      placeholder="Filter step types"
      aria-label="Filter step types"
      role="combobox"
      aria-expanded="true"
      aria-controls="add-step-list"
      aria-activedescendant={items[active] ? `add-step-${items[active]?.type}` : undefined}
      {onkeydown}
      oninput={() => (active = 0)}
      onblur={(e) => { if (!(e.relatedTarget as Element | null)?.closest('#add-step-list')) onclose(); }}
    />
    <ul id="add-step-list" role="listbox" aria-label="Step types" class="mt-2 flex flex-col">
      {#each items as m, i (m.type)}
        <li
          id="add-step-{m.type}"
          role="option"
          aria-selected={i === active}
          class="flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5 {i === active ? 'bg-accent-soft text-accent-ink' : ''}"
          onpointerdown={(e) => { e.preventDefault(); onpick(m.type); }}
          onpointerenter={() => (active = i)}
        >
          <NodeIcon type={m.type} />{m.label}
        </li>
      {:else}
        <li class="px-2 py-1.5 text-ink-3">No step type matches.</li>
      {/each}
    </ul>
    <p class="mt-1 px-2 text-2xs text-ink-3">{after ? 'Enter inserts it connected after the selected step.' : 'Enter inserts it at the centre of the view.'}</p>
  </div>
{/if}
