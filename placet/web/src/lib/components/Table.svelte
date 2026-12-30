<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';
  import SortHeader from './SortHeader.svelte';
  import SkeletonRows from './SkeletonRows.svelte';
  import EmptyState from './EmptyState.svelte';
  import { rowNav } from './rowNav';
  import { compare, type Column, type Sort } from './table';

  // Data table: sortable headers (aria-sort), loading skeleton, empty state, and keyboard row
  // navigation (Up/Down/Home/End, Enter = onrowclick) when onrowclick is set.
  // Client-side sort by default; pass manualSort + onsort to sort on the server instead.
  let {
    caption,
    columns,
    rows,
    key,
    row,
    sort = $bindable(null),
    onsort,
    manualSort = false,
    loading = false,
    empty = 'Nothing here yet.',
    onrowclick,
    onrowfocus,
    selected,
    skeleton = 5,
    emptyAction,
  }: {
    caption: string;
    columns: Column<T>[];
    rows: T[];
    key: (r: T) => string | number;
    /** Renders the <td> cells of one row. */
    row: Snippet<[T]>;
    sort?: Sort;
    onsort?: (s: Sort) => void;
    manualSort?: boolean;
    loading?: boolean;
    empty?: string;
    onrowclick?: (r: T) => void;
    onrowfocus?: (r: T) => void;
    selected?: string | number | null;
    /** Skeleton rows while loading. */
    skeleton?: number;
    emptyAction?: Snippet;
  } = $props();

  const view = $derived.by(() => {
    const s = sort;
    if (!s || manualSort) return rows;
    const col = columns.find((c) => c.key === s.key);
    const get = col?.value ?? ((r: T) => (r as Record<string, unknown>)[s.key]);
    const sign = s.dir === 'ascending' ? 1 : -1;
    return [...rows].sort((a, b) => sign * compare(get(a), get(b)));
  });

  function toggle(k: string) {
    sort = sort?.key === k ? { key: k, dir: sort.dir === 'ascending' ? 'descending' : 'ascending' } : { key: k, dir: 'ascending' };
    onsort?.(sort);
  }
</script>

<table class="u-table" aria-busy={loading ? 'true' : undefined}>
  <caption class="sr-only">{caption}</caption>
  <thead>
    <tr>
      {#each columns as c (c.key)}
        {#if c.sortable}
          <SortHeader label={c.label} active={sort?.key === c.key} dir={sort?.dir} align={c.align} onsort={() => toggle(c.key)} />
        {:else}
          <th scope="col" class={c.align === 'right' ? 'text-right' : ''}>{c.label}</th>
        {/if}
      {/each}
    </tr>
  </thead>
  <tbody
    use:rowNav={{
      onEnter: (i) => {
        const r = view[i];
        if (r && onrowclick) onrowclick(r);
      },
      onFocus: (i) => {
        const r = view[i];
        if (r && onrowfocus) onrowfocus(r);
      },
    }}
  >
    {#if loading}
      <SkeletonRows rows={skeleton} cols={columns.length} />
    {:else if view.length === 0}
      <tr><td colspan={columns.length}><EmptyState compact message={empty} action={emptyAction} /></td></tr>
    {:else}
      {#each view as r (key(r))}
        <tr
          data-row={onrowclick ? '' : undefined}
          aria-selected={onrowclick ? selected === key(r) : undefined}
          onclick={onrowclick ? () => onrowclick(r) : undefined}
        >
          {@render row(r)}
        </tr>
      {/each}
    {/if}
  </tbody>
</table>
