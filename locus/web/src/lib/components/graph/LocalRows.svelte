<script lang="ts">
  import type { Viewer } from '../../graph/viewer.svelte';
  import ExpressionRow from './ExpressionRow.svelte';

  // Explore mode: the viewer's own rows under the author's. Editable, evaluated with the link's
  // assessment profile, kept in memory only (no autosave, gone on reload).
  let { viewer }: { viewer: Viewer } = $props();
  const base = $derived(viewer.state.expressions.length);
  const uid = $props.id();
</script>

<section class="border-t border-line" aria-labelledby="yours-{uid}" data-testid="local-rows">
  <div class="flex items-center justify-between gap-2 px-4 pb-1 pt-3">
    <h3 id="yours-{uid}" class="text-2xs font-semibold uppercase tracking-[.06em] text-accent-ink">Yours · not saved</h3>
    {#if viewer.local.length}<span class="num text-2xs text-ink-3">{viewer.local.length}</span>{/if}
  </div>
  {#if viewer.local.length}
    <ol role="list" aria-label="Your expressions, not saved">
      {#each viewer.local as e, i (e.id)}
        <ExpressionRow
          expr={e}
          index={base + i + 1}
          result={viewer.results.get(e.id)}
          playing={viewer.player.playing(e.id)}
          speed={viewer.player.speed(e.id)}
          liveValue={viewer.player.value(e.id)}
          ops={viewer.localOps}
        />
      {/each}
    </ol>
  {:else}
    <p class="px-4 text-xs text-ink-3">Try your own rows next to the author’s. They stay in this tab.</p>
  {/if}
  <div class="px-3 py-2">
    <button type="button" class="u-btn u-btn-ghost h-8 gap-1.5 px-2 text-accent-ink" onclick={() => viewer.addLocal()}>
      <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M6 1.5v9M1.5 6h9" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" /></svg>
      Add expression
    </button>
  </div>
</section>
