<script lang="ts" module>
  /** Display bucket for P(L): 0 <.25, 1 <.50, 2 <.75, 3 <.95, 4 mastered (design spec). */
  export function bucket(p: number | null, mastered: boolean): number {
    if (p == null) return -1;
    if (mastered) return 4;
    return p < 0.25 ? 0 : p < 0.5 ? 1 : p < 0.75 ? 2 : 3;
  }
  const BG = ['bg-mastery-0 text-mastery-0-fg', 'bg-mastery-1 text-mastery-1-fg', 'bg-mastery-2 text-mastery-2-fg', 'bg-mastery-3 text-mastery-3-fg', 'bg-mastery-4 text-mastery-4-fg'];
  export function bucketClass(b: number): string {
    return BG[b] ?? 'bg-surface-2 text-ink-3';
  }
</script>

<script lang="ts">
  import { pl } from '../format';

  // Heatmap cell (td). As a button it opens that student's trace; roving tabindex is owned by the grid.
  let {
    p,
    mastered,
    label,
    onclick,
    tabindex = -1,
    row,
    col,
  }: {
    p: number | null;
    mastered: boolean;
    /** Accessible name: "Dana Whitfield, Distribute, 0.41, in progress". */
    label: string;
    onclick?: () => void;
    tabindex?: number;
    row?: number;
    col?: number;
  } = $props();

  const b = $derived(bucket(p, mastered));
</script>

<td class="p-0.5">
  {#if onclick}
    <button
      type="button"
      class="cell num grid h-10 w-14 place-items-center rounded-sm text-sm {bucketClass(b)}"
      aria-label={label}
      {tabindex}
      data-row={row}
      data-col={col}
      {onclick}>{pl(p)}</button
    >
  {:else}
    <span class="num grid h-10 w-14 place-items-center rounded-sm text-sm font-medium {bucketClass(b)}"><span aria-hidden="true">{pl(p)}</span><span class="sr-only">{label}</span></span>
  {/if}
</td>

<style>
  .cell:hover,
  .cell:focus-visible {
    box-shadow: inset 0 0 0 1px var(--u-line-strong);
  }
</style>
