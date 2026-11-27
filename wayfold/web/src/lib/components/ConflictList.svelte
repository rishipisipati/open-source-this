<script lang="ts">
  import type { Conflict } from '../api/types';
  import { sevIcon, sevLabel, sevRank, sevSoft, sevText } from '../visual';

  // Conflicts exactly as the API returned them (title/message are display-ready); sorted for display only.
  let {
    conflicts,
    selected = null,
    onselect,
    pending = false,
  }: {
    conflicts: Conflict[];
    selected?: number | null;
    onselect?: (c: Conflict, i: number) => void;
    pending?: boolean;
  } = $props();

  const sorted = $derived(
    conflicts
      .map((c, i) => ({ c, i }))
      .sort((a, b) => sevRank[a.c.severity] - sevRank[b.c.severity] || (a.c.day_index ?? 99) - (b.c.day_index ?? 99) || a.i - b.i),
  );
</script>

<section aria-labelledby="conflicts-h" aria-busy={pending} class="transition-opacity {pending ? 'opacity-50' : ''}">
  <h2 id="conflicts-h" class="mb-2 font-sans text-2xs font-semibold uppercase tracking-[0.08em] text-ink-3">
    Conflicts · {conflicts.length}
  </h2>
  {#if conflicts.length === 0}
    <p class="flex items-start gap-2 text-ok-ink" data-testid="no-conflicts">
      <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true" class="mt-0.5 shrink-0"><path d="M3 8.5l3 3 7-7" /></svg>
      No conflicts. This plan fits your party's rules.
    </p>
  {:else}
    <ul class="grid gap-1.5" aria-label="Conflicts">
      {#each sorted as { c, i } (i)}
        <li>
          <button
            type="button"
            id="conflict-{i}"
            class="grid w-full grid-cols-[18px_1fr] gap-2 rounded-md border p-2 text-left {sevSoft[c.severity]} {selected === i ? 'border-accent' : 'border-line'}"
            aria-pressed={selected === i}
            onclick={() => onselect?.(c, i)}
          >
            <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" class="mt-0.5 {sevText[c.severity]}" role="img" aria-label={sevLabel[c.severity]}><path d={sevIcon[c.severity]} /></svg>
            <span><b class="block font-semibold">{c.title}</b><span class="text-ink-2">{c.message}</span></span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>
