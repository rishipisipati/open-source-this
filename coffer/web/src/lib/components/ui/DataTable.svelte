<script lang="ts" module>
  export interface Column {
    key: string;
    label: string;
    sortable?: boolean;
    align?: 'left' | 'right';
    width?: string;
    srOnly?: boolean;
  }
</script>

<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';

  /**
   * Selectable data grid with roving tabindex: Up/Down/Home/End/PageUp/PageDown move,
   * Enter opens, Space selects, `x` toggles the checkbox. Other keys go to `onkey`.
   */
  let {
    rows,
    columns,
    getKey,
    cell,
    label,
    sort = null,
    onsort,
    activeKey = $bindable(null),
    selected = $bindable(new Set<string>()),
    checkboxes = false,
    onopen,
    onkey,
    rowClass,
    footer,
    grid = $bindable(null),
  }: {
    rows: T[];
    columns: Column[];
    getKey: (r: T) => string;
    cell: Snippet<[T, string]>;
    label: string;
    sort?: { key: string; dir: 'asc' | 'desc' } | null;
    onsort?: (key: string) => void;
    activeKey?: string | null;
    selected?: Set<string>;
    checkboxes?: boolean;
    onopen?: (r: T) => void;
    onkey?: (e: KeyboardEvent, r: T | null) => boolean;
    rowClass?: (r: T) => string;
    footer?: Snippet;
    grid?: HTMLTableElement | null;
  } = $props();

  const rowEls: Record<string, HTMLTableRowElement | null> = $state({});
  const activeIndex = $derived(rows.findIndex((r) => getKey(r) === activeKey));
  const focusKey = $derived(activeIndex >= 0 ? activeKey : rows[0] ? getKey(rows[0]) : null);

  function focusRow(i: number) {
    const r = rows[Math.max(0, Math.min(rows.length - 1, i))];
    if (!r) return;
    activeKey = getKey(r);
    rowEls[getKey(r)]?.focus();
  }

  function toggle(k: string) {
    const next = new Set(selected);
    if (next.has(k)) next.delete(k);
    else next.add(k);
    selected = next;
  }

  function onkeydown(e: KeyboardEvent, r: T, i: number) {
    const k = getKey(r);
    if (e.altKey || e.metaKey || e.ctrlKey) {
      if (onkey?.(e, r)) e.preventDefault();
      return;
    }
    switch (e.key) {
      case 'ArrowDown':
        e.preventDefault();
        focusRow(i + 1);
        return;
      case 'ArrowUp':
        e.preventDefault();
        focusRow(i - 1);
        return;
      case 'Home':
        e.preventDefault();
        focusRow(0);
        return;
      case 'End':
        e.preventDefault();
        focusRow(rows.length - 1);
        return;
      case 'PageDown':
        e.preventDefault();
        focusRow(i + 10);
        return;
      case 'PageUp':
        e.preventDefault();
        focusRow(i - 10);
        return;
      case 'Enter':
        e.preventDefault();
        onopen?.(r);
        return;
      case ' ':
        e.preventDefault();
        toggle(k);
        return;
      case 'x':
        if (checkboxes) {
          e.preventDefault();
          toggle(k);
          return;
        }
    }
    if (onkey?.(e, r)) e.preventDefault();
  }

  function ariaSort(c: Column): 'ascending' | 'descending' | 'none' | undefined {
    if (!c.sortable) return undefined;
    if (sort?.key !== c.key) return 'none';
    return sort.dir === 'asc' ? 'ascending' : 'descending';
  }
</script>

<table bind:this={grid} role="grid" aria-label={label} aria-multiselectable={checkboxes ? 'true' : undefined} class="w-full table-fixed border-collapse text-sm">
  <thead class="sticky top-0 z-10">
    <tr class="h-7 bg-sunken text-left text-xs font-semibold text-muted">
      {#if checkboxes}<th scope="col" class="w-9 border-b border-line pl-3"><span class="sr-only">Selected</span></th>{/if}
      {#each columns as c (c.key)}
        <th scope="col" aria-sort={ariaSort(c)} class="border-b border-line px-3 font-semibold {c.align === 'right' ? 'text-right' : ''}" style={c.width ? `width:${c.width}` : undefined}>
          {#if c.sortable && onsort}
            <button
              type="button"
              class="inline-flex h-6 items-center gap-1 rounded-sm hover:text-ink {sort?.key === c.key ? 'text-ink' : ''}"
              tabindex="-1"
              onclick={() => onsort(c.key)}
            >
              {c.label}
              <span aria-hidden="true" class="font-mono text-2xs">{sort?.key === c.key ? (sort.dir === 'asc' ? '↑' : '↓') : ''}</span>
            </button>
          {:else}
            <span class={c.srOnly ? 'sr-only' : ''}>{c.label}</span>
          {/if}
        </th>
      {/each}
    </tr>
  </thead>
  <tbody>
    {#each rows as r, i (getKey(r))}
      {@const k = getKey(r)}
      {@const isSel = selected.has(k)}
      {@const isActive = k === activeKey}
      <tr
        bind:this={rowEls[k]}
        tabindex={k === focusKey ? 0 : -1}
        aria-selected={isSel || isActive}
        class="relative h-row cursor-default border-b border-line -outline-offset-2 {isSel || isActive ? 'bg-accent-soft' : 'hover:bg-sunken/60'} {rowClass?.(r) ?? ''}"
        onclick={() => {
          activeKey = k;
          onopen?.(r);
        }}
        onfocus={() => (activeKey = k)}
        onkeydown={(e) => onkeydown(e, r, i)}
      >
        {#if checkboxes}
          <td class="relative pl-3">
            {#if isSel || isActive}<span class="absolute inset-y-0 left-0 w-0.5 bg-accent" aria-hidden="true"></span>{/if}
            <input
              type="checkbox"
              tabindex="-1"
              class="size-3.5 accent-(--c-accent)"
              checked={isSel}
              aria-label="Select row"
              onclick={(e) => {
                e.stopPropagation();
                toggle(k);
              }}
            />
          </td>
        {/if}
        {#each columns as c, ci (c.key)}
          <td class="relative truncate px-3 {c.align === 'right' ? 'text-right font-mono tabular' : ''}">
            {#if !checkboxes && ci === 0 && (isSel || isActive)}<span class="absolute inset-y-0 left-0 w-0.5 bg-accent" aria-hidden="true"></span>{/if}
            {@render cell(r, c.key)}
          </td>
        {/each}
      </tr>
    {/each}
  </tbody>
</table>
{@render footer?.()}
