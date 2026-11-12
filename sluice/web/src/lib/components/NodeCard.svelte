<script lang="ts">
  import { KIND_META, studio } from '../studio.svelte';
  import type { FlowNode } from '../types';
  import Icon from './Icon.svelte';

  let {
    node,
    selected,
    visited,
    active,
    hasIssue,
    onpointerdown,
    onportdown
  }: {
    node: FlowNode;
    selected: boolean;
    visited: boolean;
    active: boolean;
    hasIssue: boolean;
    onpointerdown: (e: PointerEvent) => void;
    onportdown: (e: PointerEvent) => void;
  } = $props();

  const meta = $derived(KIND_META[node.kind]);
  const branches = $derived(studio.active.edges.filter((e) => e.from === node.id).length);

  const TONE: Record<string, { icon: string; ring: string; chip: string; text: string }> = {
    start: { icon: 'start', ring: 'border-tide-400/50', chip: 'bg-tide-400/15 text-tide-300', text: 'text-tide-300' },
    end: { icon: 'flag', ring: 'border-mist-300/40', chip: 'bg-mist-300/10 text-mist-100', text: 'text-mist-100' },
    task: { icon: 'user', ring: 'border-iris-400/35', chip: 'bg-iris-400/15 text-iris-300', text: 'text-iris-300' },
    decision: { icon: 'diamond', ring: 'border-brass-400/40', chip: 'bg-brass-400/15 text-brass-300', text: 'text-brass-300' },
    automation: { icon: 'bolt', ring: 'border-orchid-400/35', chip: 'bg-orchid-400/15 text-orchid-400', text: 'text-orchid-400' }
  };
  const tone = $derived(TONE[node.kind]);
  const round = $derived(node.kind === 'start' || node.kind === 'end');

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      studio.selection = { type: 'node', id: node.id };
    }
  }
</script>

<div
  data-node-id={node.id}
  role="button"
  tabindex="0"
  aria-label="{meta.label}: {node.label}"
  aria-pressed={selected}
  {onkeydown}
  {onpointerdown}
  class="group absolute select-none touch-none"
  style="left:{node.x}px; top:{node.y}px; width:{meta.w}px; height:{meta.h}px;"
>
  <div
    class="relative flex h-full w-full flex-col border bg-ink-850/95 shadow-[0_10px_30px_-12px_rgba(0,0,0,.8)] backdrop-blur transition-[box-shadow,border-color,transform] duration-150
      {round ? 'items-center justify-center rounded-full px-4' : 'rounded-2xl'}
      {tone.ring}
      {selected ? '!border-tide-400 shadow-[0_0_0_3px_rgba(94,234,212,.22),0_14px_36px_-12px_rgba(0,0,0,.9)]' : 'group-hover:border-ink-500'}
      {visited && !selected ? '!border-brass-400/80 shadow-[0_0_24px_-6px_rgba(245,184,75,.55)]' : ''}
      {active ? 'pulse !border-brass-400' : ''}"
  >
    {#if round}
      <div class="flex items-center gap-2">
        <span class="grid size-6 place-items-center rounded-full {tone.chip}"><Icon name={tone.icon} size={14} /></span>
        <span class="max-w-[80px] truncate text-[13px] font-semibold">{node.label}</span>
      </div>
    {:else}
      <div class="flex items-center gap-1.5 px-3 pt-2.5">
        <span class="grid size-5 place-items-center rounded-md {tone.chip}"><Icon name={tone.icon} size={12} stroke={2} /></span>
        <span class="text-[10px] font-semibold tracking-[0.12em] uppercase {tone.text}">{node.kind === 'task' ? 'Task' : meta.label}</span>
        {#if node.kind === 'task' && node.assignee}
          <span class="ml-auto max-w-[96px] truncate rounded-full bg-ink-700 px-1.5 py-px text-[10px] text-mist-300">{node.assignee}</span>
        {/if}
      </div>
      <div class="truncate px-3 pt-1 text-[14px] leading-snug font-semibold">{node.label}</div>
      <div class="mt-auto truncate px-3 pb-2 text-[11px] text-mist-400">
        {#if node.kind === 'task'}
          {(node.fields ?? []).length} field{(node.fields ?? []).length === 1 ? '' : 's'}
          {#if node.fields?.length}· <span class="font-mono text-[10.5px]">{node.fields.map((f) => f.key).join(', ')}</span>{/if}
        {:else if node.kind === 'automation'}
          <span class="font-mono text-[10.5px] text-mist-300">
            {#if node.assignments?.[0]}{node.assignments[0].key} = {node.assignments[0].expr}{:else}no assignments{/if}
          </span>
        {:else if node.kind === 'decision'}
          {branches} branch{branches === 1 ? '' : 'es'}
        {/if}
      </div>
    {/if}

    {#if hasIssue}
      <span class="absolute -top-1.5 -right-1.5 grid size-4 place-items-center rounded-full bg-coral-400 text-[10px] font-bold text-ink-950" title="Has issues">!</span>
    {/if}
  </div>

  {#if node.kind !== 'start'}
    <span class="pointer-events-none absolute top-1/2 -left-[5px] size-2.5 -translate-y-1/2 rounded-full border-2 border-ink-900 bg-mist-400"></span>
  {/if}
  {#if node.kind !== 'end' && studio.mode === 'design'}
    <button
      type="button"
      aria-label="Drag to connect from {node.label}"
      tabindex="-1"
      onpointerdown={onportdown}
      class="absolute top-1/2 -right-[9px] grid size-[18px] -translate-y-1/2 cursor-crosshair place-items-center rounded-full"
    >
      <span class="size-2.5 rounded-full border-2 border-ink-900 bg-tide-400 transition group-hover:scale-125 group-hover:shadow-[0_0_0_4px_rgba(94,234,212,.25)]"></span>
    </button>
  {/if}
</div>
