<script lang="ts" module>
  export interface Column {
    key: string;
    label: string;
    align?: 'left' | 'right' | 'center';
    sortable?: boolean;
    width?: string;
    srLabel?: string;
  }
</script>

<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import Skeleton from './Skeleton.svelte';

  interface Props {
    rows: T[];
    columns: Column[];
    rowKey: (r: T) => string | number;
    cell: Snippet<[T, Column, number]>;
    label: string;
    selected?: number;
    onopen?: (r: T, i: number) => void;
    onselect?: (r: T, i: number) => void;
    sort?: string;
    onsort?: (key: string) => void;
    status?: 'loading' | 'error' | 'ready';
    empty?: Snippet;
    error?: Snippet;
    loadingRows?: number;
    rowcount?: number;
    rowClass?: (r: T) => string;
    testid?: string;
  }
  let {
    rows,
    columns,
    rowKey,
    cell,
    label,
    selected = $bindable(-1),
    onopen,
    onselect,
    sort,
    onsort,
    status = 'ready',
    empty,
    error,
    loadingRows = 8,
    rowcount,
    rowClass,
    testid,
  }: Props = $props();

  let tbody: HTMLTableSectionElement | null = $state(null);

  export function move(delta: number, focus = true) {
    if (rows.length === 0) return;
    const next = Math.max(0, Math.min(rows.length - 1, (selected < 0 ? (delta > 0 ? -1 : rows.length) : selected) + delta));
    select(next, focus);
  }
  export function select(i: number, focus = true) {
    selected = i;
    onselect?.(rows[i], i);
    if (focus) focusRow(i);
  }
  export function focusRow(i = selected) {
    const tr = tbody?.querySelector<HTMLElement>(`tr[data-index="${i}"]`);
    tr?.focus({ preventScroll: false });
    tr?.scrollIntoView({ block: 'nearest' });
  }
  export function openSelected() {
    if (selected >= 0 && rows[selected]) onopen?.(rows[selected], selected);
  }

  function sortState(key: string): 'ascending' | 'descending' | 'none' {
    if (!sort) return 'none';
    if (sort === key) return 'ascending';
    if (sort === '-' + key) return 'descending';
    return 'none';
  }
  const alignCls = (a?: string) => (a === 'right' ? 'text-right' : a === 'center' ? 'text-center' : 'text-left');
</script>

<table role="grid" aria-label={label} aria-rowcount={(rowcount ?? rows.length) + 1} class="w-full border-separate border-spacing-0 text-sm" data-testid={testid}>
  <thead>
    <tr aria-rowindex={1}>
      {#each columns as c (c.key)}
        <th
          role="columnheader"
          scope="col"
          aria-sort={c.sortable ? sortState(c.key) : undefined}
          class="sticky top-0 z-[1] h-8 border-b border-border bg-surface px-3 text-2xs font-semibold tracking-[var(--tracking-caps)] text-fg-muted uppercase {alignCls(c.align)}"
          style={c.width ? `width:${c.width}` : undefined}
        >
          {#if c.sortable && onsort}
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-xs uppercase hover:text-fg {c.align === 'right' ? 'flex-row-reverse' : ''}"
              onclick={() => onsort?.(c.key)}
            >
              {c.label}
              {#if sortState(c.key) !== 'none'}
                <span class={sortState(c.key) === 'ascending' ? 'rotate-180' : ''}><Icon name="chevronDown" size={12} /></span>
              {/if}
            </button>
          {:else}
            {#if c.srLabel}<span class="sr-only">{c.srLabel}</span>{/if}<span aria-hidden={c.srLabel ? 'true' : undefined}>{c.label}</span>
          {/if}
        </th>
      {/each}
    </tr>
  </thead>
  <tbody bind:this={tbody}>
    {#if status === 'loading'}
      {#each Array.from({ length: loadingRows }, (_, i) => i) as i (i)}
        <tr aria-hidden="true">
          {#each columns as c (c.key)}
            <td class="h-9 border-b border-border px-3"><Skeleton w={c.align === 'right' ? '60%' : '80%'} class={c.align === 'right' ? 'ml-auto' : ''} /></td>
          {/each}
        </tr>
      {/each}
    {:else if status === 'error'}
      <tr><td role="gridcell" colspan={columns.length} class="border-b border-border">{@render error?.()}</td></tr>
    {:else if rows.length === 0}
      <tr><td role="gridcell" colspan={columns.length} class="border-b border-border">{@render empty?.()}</td></tr>
    {:else}
      {#each rows as r, i (rowKey(r))}
        <tr
          data-index={i}
          aria-rowindex={i + 2}
          aria-selected={i === selected}
          tabindex={i === selected || (selected < 0 && i === 0) ? 0 : -1}
          class="group h-9 cursor-default outline-none hover:bg-surface-2 focus-visible:bg-surface-2 focus-visible:shadow-[inset_0_0_0_2px_var(--ring)] {i === selected
            ? '!bg-accent-soft'
            : ''} {rowClass?.(r) ?? ''}"
          onclick={() => select(i, true)}
          ondblclick={() => onopen?.(r, i)}
          onkeydown={(e) => {
            if (e.target !== e.currentTarget) return;
            if (e.key === 'Enter') {
              e.preventDefault();
              onopen?.(r, i);
            } else if (e.key === 'ArrowDown') {
              e.preventDefault();
              move(1);
            } else if (e.key === 'ArrowUp') {
              e.preventDefault();
              move(-1);
            }
          }}
        >
          {#each columns as c, ci (c.key)}
            <td
              role="gridcell"
              class="border-b border-border px-3 {alignCls(c.align)} {ci === 0 ? 'border-l-2 ' + (i === selected ? 'border-l-accent' : 'border-l-transparent') : ''}"
            >
              {@render cell(r, c, i)}
            </td>
          {/each}
        </tr>
      {/each}
    {/if}
  </tbody>
</table>
