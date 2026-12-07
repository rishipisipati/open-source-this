<script lang="ts">
  import type { S } from '../api/client';
  import { readCell, cellClass, type CellKind } from '../cells';
  import { sha7, dateTime } from '../format';
  import { ui } from '../state/ui.svelte';

  let { history }: { history: S['HistoryCell'][] } = $props();
  const cells = $derived(history.slice(-60).map((h) => ({ h, v: readCell(h.cell) })));
  const summary = $derived.by(() => {
    const c: Partial<Record<CellKind, number>> = {};
    let q = 0;
    for (const { v } of cells) {
      c[v.kind] = (c[v.kind] ?? 0) + 1;
      if (v.quarantined) q++;
    }
    const parts = [
      c.pass && `${c.pass} pass`,
      c.retry && `${c.retry} retry-passed`,
      c.fail && `${c.fail} fail`,
      c.broken && `${c.broken} broken`,
      c.skipped && `${c.skipped} skipped`,
      q && `${q} while quarantined`,
    ].filter(Boolean);
    return `Last ${cells.length} runs: ${parts.join(', ') || 'none'}`;
  });
</script>

<div role="img" aria-label={summary} class="strip">
  {#each cells as { h, v } (h.run_id)}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <span
      class="{cellClass(v)} cell"
      title="{sha7(h.sha)} · {h.branch} · {v.attempts.join(', ') || 'did not run'} · {dateTime(h.started_at)}"
      onclick={() => ui.openRun(h.run_id)}
    ></span>
  {/each}
</div>

<style>
  .strip {
    display: flex;
    gap: 2px;
    flex-wrap: wrap;
  }
  .cell {
    width: 12px;
    height: 16px;
    cursor: pointer;
  }
  @media (min-width: 640px) {
    .strip {
      flex-wrap: nowrap;
    }
    .cell {
      flex: 1 1 0;
      width: auto;
      min-width: 6px;
      max-width: 14px;
    }
  }
  .cell:hover {
    outline: 1px solid var(--h-text);
    outline-offset: 1px;
  }
</style>
