<script lang="ts" module>
  export interface Column {
    key: string;
    label: string;
    align?: 'left' | 'right';
    class?: string;
    sr?: boolean;
  }
</script>

<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';
  import Skeleton from './Skeleton.svelte';
  import { isTyping } from '../util';
  import { layers } from '../stores/layers.svelte';

  let {
    label,
    columns,
    rows,
    rowKey,
    cell,
    loading = false,
    loadingLabel = 'Loading',
    skeletonRows = 10,
    dense = false,
    onopen,
    selected = $bindable(new Set<string>()),
    keyboard = false,
    activeKey = null,
  }: {
    label: string;
    columns: Column[];
    rows: T[];
    rowKey: (r: T) => string;
    cell: Snippet<[T, string]>;
    loading?: boolean;
    loadingLabel?: string;
    skeletonRows?: number;
    dense?: boolean;
    onopen?: (r: T, el: HTMLElement) => void;
    selected?: Set<string>;
    /** Enable page-level j/k/Enter/x navigation. */
    keyboard?: boolean;
    activeKey?: string | null;
  } = $props();

  let cursor = $state(-1);
  let body: HTMLTableSectionElement | undefined = $state();

  function focusRow(i: number) {
    cursor = Math.max(0, Math.min(rows.length - 1, i));
    (body?.children[cursor] as HTMLElement | undefined)?.focus();
  }
  function onwin(e: KeyboardEvent) {
    if (!keyboard || isTyping(e) || layers.any || e.metaKey || e.ctrlKey || e.altKey || !rows.length) return;
    if (e.key === 'j') { e.preventDefault(); focusRow(cursor + 1); }
    else if (e.key === 'k') { e.preventDefault(); focusRow(cursor - 1); }
  }
  function rowKeydown(e: KeyboardEvent, r: T, i: number) {
    if (e.key === 'Enter' && onopen) { e.preventDefault(); onopen(r, e.currentTarget as HTMLElement); }
    else if (e.key === 'x') {
      const k = rowKey(r);
      const s = new Set(selected);
      if (s.has(k)) s.delete(k); else s.add(k);
      selected = s;
    } else if (e.key === 'ArrowDown') { e.preventDefault(); focusRow(i + 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); focusRow(i - 1); }
  }
</script>

<svelte:window onkeydown={onwin} />
<table class="w-full table-fixed border-separate border-spacing-0 text-sm" aria-busy={loading ? 'true' : undefined}>
  <caption class="sr-only">{label}</caption>
  <thead>
    <tr>
      {#each columns as c (c.key)}
        <th scope="col" class="sticky top-0 z-10 h-8 border-b border-border bg-surface px-3 text-2xs font-semibold uppercase tracking-wide text-muted {c.align === 'right' ? 'text-right' : 'text-left'} {c.class ?? ''}">
          {#if c.sr}<span class="sr-only">{c.label}</span>{:else}{c.label}{/if}
        </th>
      {/each}
    </tr>
  </thead>
  <tbody bind:this={body}>
    {#if loading}
      {#each Array(skeletonRows) as _, i (i)}
        <tr>{#each columns as c (c.key)}<td class="h-9 border-b border-border px-3 {c.class ?? ''}"><Skeleton class="h-3.5 w-3/4" /></td>{/each}</tr>
      {/each}
    {:else}
      {#each rows as r, i (rowKey(r))}
        {@const k = rowKey(r)}
        <tr
          tabindex={onopen ? (i === Math.max(cursor, 0) ? 0 : -1) : undefined}
          aria-selected={selected.has(k) || activeKey === k ? 'true' : undefined}
          class="group outline-offset-[-2px] {onopen ? 'cursor-pointer' : ''} {selected.has(k) || activeKey === k ? 'bg-accent-soft' : 'hover:bg-sunken'}"
          onclick={(e) => { if (!(e.target as HTMLElement).closest('button,a,input,select')) onopen?.(r, e.currentTarget); }}
          onkeydown={(e) => rowKeydown(e, r, i)}
          onfocus={() => (cursor = i)}
        >
          {#each columns as c (c.key)}
            <td class="{dense ? 'h-8' : 'h-9'} truncate border-b border-border px-3 {c.align === 'right' ? 'text-right tabular' : ''} {c.class ?? ''}">{@render cell(r, c.key)}</td>
          {/each}
        </tr>
      {/each}
    {/if}
  </tbody>
</table>
{#if loading}<p class="sr-only" role="status">{loadingLabel}</p>{/if}
