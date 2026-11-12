<script lang="ts">
  import { ws } from '../workspace.svelte';
  const rows: [string, string][] = [
    ['1 – 4', 'Switch view'],
    ['[  ]', 'Previous / next day'],
    ['A', 'Auto-schedule the week (keeps pinned shifts)'],
    ['F', 'Fill gaps on this day, keeping every shift'],
    ['← →', 'Move selected shift 30 min'],
    ['Shift + ← →', 'Shorten / lengthen selected shift'],
    ['↑ ↓', 'Hand the shift to the person above / below'],
    ['P', 'Pin or unpin (auto-schedule leaves pins alone)'],
    ['Delete', 'Remove selected shift'],
    ['⌘/Ctrl + Z', 'Undo (add Shift to redo)'],
    ['Esc', 'Deselect / close']
  ];
</script>

<div class="fixed inset-0 z-40 grid place-items-center bg-black/40 p-4" role="presentation" onclick={() => (ws.help = false)}>
  <div class="panel w-full max-w-md p-5 shadow-xl" role="dialog" aria-modal="true" aria-labelledby="help-title" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
    <div class="mb-3 flex items-center justify-between">
      <h2 id="help-title" class="text-lg font-bold">Keyboard shortcuts</h2>
      <button class="btn btn-ghost btn-sm" onclick={() => (ws.help = false)}>Close</button>
    </div>
    <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-[13px]">
      {#each rows as [k, d] (k)}
        <dt class="text-right"><kbd>{k}</kbd></dt>
        <dd class="text-muted">{d}</dd>
      {/each}
    </dl>
    <p class="hint mt-4">On the board: drag a shift to move it, drag its edges to resize, drag on an empty row to draw a new shift.</p>
  </div>
</div>
