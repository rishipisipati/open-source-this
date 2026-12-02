<script lang="ts" module>
  export interface Column {
    key: string;
    label: string;
    align?: 'left' | 'right';
    sortable?: boolean;
    width?: string;
    srOnly?: boolean;
  }
</script>

<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';

  interface Props {
    label: string;
    columns: Column[];
    rows: T[];
    rowKey: (row: T) => string | number;
    cell: Snippet<[T, Column, number]>;
    /** Interactive grid with roving tabindex (Requests, Creators). */
    grid?: boolean;
    focused?: number;
    selectedKeys?: (string | number)[];
    sort?: string;
    order?: 'asc' | 'desc';
    onsort?: (key: string) => void;
    onrowclick?: (row: T, index: number) => void;
    onrowfocus?: (index: number) => void;
    rowLabel?: (row: T) => string;
    sticky?: boolean;
  }
  let {
    label,
    columns,
    rows,
    rowKey,
    cell,
    grid = false,
    focused = $bindable(-1),
    selectedKeys = [],
    sort,
    order = 'desc',
    onsort,
    onrowclick,
    onrowfocus,
    rowLabel,
    sticky = true,
  }: Props = $props();

  const rowEls: HTMLTableRowElement[] = $state([]);

  export function focusRow(i: number): void {
    rowEls[i]?.focus();
  }

  $effect(() => {
    if (focused >= 0) rowEls[focused]?.scrollIntoView({ block: 'nearest' });
  });

  function ariaSort(c: Column): 'ascending' | 'descending' | 'none' | undefined {
    if (!c.sortable) return undefined;
    if (sort !== c.key) return 'none';
    return order === 'asc' ? 'ascending' : 'descending';
  }
</script>

<table class="w-full border-separate border-spacing-0 text-sm" role={grid ? 'grid' : undefined} aria-label={label}>
  <thead>
    <tr>
      {#each columns as c (c.key)}
        <th
          scope="col"
          aria-sort={ariaSort(c)}
          style:width={c.width}
          class="label h-7 border-b border-border bg-surface-sunken px-3 font-semibold {sticky ? 'sticky top-0 z-10' : ''}
            {c.align === 'right' ? 'text-right' : 'text-left'}"
        >
          {#if c.sortable && onsort}
            <button type="button" class="inline-flex items-center gap-1 uppercase hover:text-fg {sort === c.key ? 'text-fg' : ''}" onclick={() => onsort?.(c.key)}>
              {c.label}<span aria-hidden="true" class="num">{sort === c.key ? (order === 'asc' ? '↑' : '↓') : ''}</span>
            </button>
          {:else}
            <span class={c.srOnly ? 'sr-only' : ''}>{c.label}</span>
          {/if}
        </th>
      {/each}
    </tr>
  </thead>
  <tbody>
    {#each rows as row, i (rowKey(row))}
      {@const selected = selectedKeys.includes(rowKey(row))}
      <tr
        bind:this={rowEls[i]}
        tabindex={grid ? (i === (focused < 0 ? 0 : focused) ? 0 : -1) : undefined}
        aria-selected={grid ? selected || i === focused : undefined}
        aria-label={rowLabel?.(row)}
        data-focused={i === focused ? '' : undefined}
        data-selected={selected ? '' : undefined}
        class="trow group {onrowclick ? 'cursor-pointer' : ''}"
        onclick={() => {
          focused = i;
          onrowclick?.(row, i);
        }}
        onfocus={() => {
          if (focused !== i) {
            focused = i;
            onrowfocus?.(i);
          }
        }}
      >
        {#each columns as c (c.key)}
          <td role={grid ? 'gridcell' : undefined} class="h-(--layout-row) border-b border-border px-3 {c.align === 'right' ? 'num text-right' : ''}">
            {@render cell(row, c, i)}
          </td>
        {/each}
      </tr>
    {/each}
  </tbody>
</table>
