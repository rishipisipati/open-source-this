<script lang="ts">
  import type { Thread } from '../api/types';
  import CodeChips from '../components/CodeChips.svelte';
  import { who } from '../coding';
  import { LOCALE, TIME_ZONE } from '../format';
  const short = new Intl.DateTimeFormat(LOCALE, { day: 'numeric', month: 'short', timeZone: TIME_ZONE });
  const day = (v: string | null) => (v ? short.format(new Date(v)) : 'n/a');
  // Thread tree (role=tree): indent per depth, inclusive markers, current doc highlighted. Up/Down move, Enter jumps.
  let { thread, current, onjump, el = $bindable(null) }: { thread: Thread; current: number; onjump: (id: number) => void; el?: HTMLElement | null } = $props();
  const LINKED: Record<string, string> = { headers: 'linked by Message-ID', subject_fallback: 'linked by subject + participants', mixed: 'linked by Message-ID and subject fallback' };
  let focusIdx = $state(0);
  $effect(() => {
    const i = thread.nodes.findIndex((n) => n.doc_id === current);
    focusIdx = i < 0 ? 0 : i;
  });
  function onkeydown(e: KeyboardEvent) {
    const n = thread.nodes.length;
    let j = -1;
    if (e.key === 'ArrowDown') j = Math.min(n - 1, focusIdx + 1);
    else if (e.key === 'ArrowUp') j = Math.max(0, focusIdx - 1);
    else if (e.key === 'Home') j = 0;
    else if (e.key === 'End') j = n - 1;
    else if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      const node = thread.nodes[focusIdx];
      if (node) onjump(node.doc_id);
      return;
    }
    if (j < 0) return;
    e.preventDefault();
    focusIdx = j;
    el?.querySelectorAll<HTMLElement>('[role=treeitem]')[j]?.focus();
  }
</script>

<p class="mb-2 text-xs text-ink-2">
  {thread.message_count} messages · {thread.inclusive_count} inclusive · {LINKED[thread.linked_by]}
  {#if thread.linked_by !== 'headers'}<span class="block text-ink-3">Some messages had no reply headers, so Winnow matched them by normalized subject and shared participants within 30 days.</span>{/if}
</p>
<ul role="tree" aria-label="Thread" bind:this={el} class="flex flex-col" {onkeydown}>
  {#each thread.nodes as node, i (node.doc_id)}
    {@const here = node.doc_id === current}
    <li
      role="treeitem"
      aria-selected={here}
      aria-current={here ? 'true' : undefined}
      aria-level={node.depth + 1}
      tabindex={i === focusIdx ? 0 : -1}
      class="w-focus flex h-7 cursor-pointer items-center gap-2 rounded-sm pr-1 text-sm {here ? 'w-row-current' : 'hover:bg-surface-2'}"
      style="padding-left: {6 + node.depth * 12}px"
      onclick={() => onjump(node.doc_id)}
      onkeydown={() => {}}
      title={node.inclusive_reason ?? undefined}
    >
      <span class="num font-mono text-2xs text-ink-3">{day(node.date)}</span>
      <span class="min-w-0 flex-1 truncate">{who(node.from)}</span>
      {#if node.inclusive}<span class="rounded-sm border border-line-strong px-1 text-2xs text-ink-2" title={node.inclusive_reason ?? 'Inclusive'}>Incl.<span class="sr-only">usive</span></span>{/if}
      <CodeChips codes={node.codes} />
    </li>
  {/each}
</ul>
