<script lang="ts">
  import { KIND_META, studio } from '../studio.svelte';
  import type { NodeKind } from '../types';
  import Icon from './Icon.svelte';

  let { onadd }: { onadd: (k: NodeKind) => void } = $props();

  const PALETTE: { kind: NodeKind; icon: string; tone: string }[] = [
    { kind: 'task', icon: 'user', tone: 'bg-iris-400/15 text-iris-300' },
    { kind: 'decision', icon: 'diamond', tone: 'bg-brass-400/15 text-brass-300' },
    { kind: 'automation', icon: 'bolt', tone: 'bg-orchid-400/15 text-orchid-400' },
    { kind: 'end', icon: 'flag', tone: 'bg-mist-300/10 text-mist-100' },
    { kind: 'start', icon: 'start', tone: 'bg-tide-400/15 text-tide-300' }
  ];

  let menu = $state(false);

  function ago(iso: string) {
    const s = (Date.now() - new Date(iso).getTime()) / 1000;
    if (s < 60) return 'just now';
    if (s < 3600) return `${Math.floor(s / 60)}m ago`;
    if (s < 86400) return `${Math.floor(s / 3600)}h ago`;
    return `${Math.floor(s / 86400)}d ago`;
  }
</script>

<aside class="panel flex h-full w-[248px] shrink-0 flex-col border-r">
  <div class="flex items-center justify-between px-4 pt-4 pb-2">
    <h2 class="label !mb-0">Processes</h2>
    <div class="relative">
      <button class="btn-ghost !px-1.5 !py-1" aria-label="New process" aria-expanded={menu} onclick={() => (menu = !menu)}>
        <Icon name="plus" />
      </button>
      {#if menu}
        <div class="rise absolute top-8 right-0 z-30 w-52 rounded-xl border border-ink-600 bg-ink-800 p-1 shadow-2xl">
          {#each [['blank', 'Blank canvas', 'Start → End'], ['expense', 'Expense approval', 'Template'], ['onboarding', 'Customer onboarding', 'Template']] as [k, t, s] (k)}
            <button
              class="flex w-full flex-col items-start rounded-lg px-2.5 py-1.5 text-left hover:bg-ink-700"
              onclick={() => {
                studio.createProcess(k as 'blank');
                menu = false;
              }}
            >
              <span class="text-[13px]">{t}</span><span class="text-[11px] text-mist-400">{s}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <nav class="flex max-h-[38%] flex-col gap-0.5 overflow-y-auto px-2" aria-label="Process library">
    {#each studio.processes as proc (proc.id)}
      {@const on = proc.id === studio.activeId}
      <div
        class="group flex items-center rounded-lg transition {on ? 'bg-ink-700/80' : 'hover:bg-ink-800'}"
      >
        <button class="flex min-w-0 flex-1 items-center gap-2.5 px-2.5 py-2 text-left" onclick={() => studio.open(proc.id)} aria-current={on}>
          <span class="h-7 w-1 shrink-0 rounded-full {on ? 'bg-tide-400' : 'bg-ink-600'}"></span>
          <span class="min-w-0">
            <span class="block truncate text-[13px] font-medium {on ? 'text-mist-100' : 'text-mist-300'}">{proc.name}</span>
            <span class="block text-[11px] text-mist-400">{proc.nodes.length} steps · {ago(proc.updatedAt)}</span>
          </span>
        </button>
        <button class="btn-ghost mr-1 !p-1 opacity-0 group-hover:opacity-100 focus:opacity-100" title="Duplicate" aria-label="Duplicate {proc.name}" onclick={() => studio.duplicate(proc.id)}>
          <Icon name="copy" size={14} />
        </button>
      </div>
    {/each}
  </nav>

  <div class="mt-4 border-t border-ink-700 px-4 pt-4">
    <h2 class="label">Building blocks</h2>
    <p class="mb-3 text-[11.5px] leading-snug text-mist-400">Drag onto the canvas, or click to drop in the middle.</p>
  </div>
  <div class="flex flex-col gap-1.5 overflow-y-auto px-3 pb-3">
    {#each PALETTE as item (item.kind)}
      <button
        draggable="true"
        disabled={studio.mode !== 'design'}
        ondragstart={(e) => {
          e.dataTransfer?.setData('application/x-sluice-kind', item.kind);
          if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy';
        }}
        onclick={() => onadd(item.kind)}
        class="group flex items-center gap-3 rounded-xl border border-ink-700 bg-ink-800/60 px-2.5 py-2 text-left transition hover:-translate-y-px hover:border-ink-500 hover:bg-ink-800 active:cursor-grabbing disabled:pointer-events-none disabled:opacity-40"
      >
        <span class="grid size-8 place-items-center rounded-lg {item.tone}"><Icon name={item.icon} size={16} /></span>
        <span class="min-w-0 flex-1">
          <span class="block text-[13px] font-semibold">{KIND_META[item.kind].label}</span>
          <span class="block truncate text-[11px] text-mist-400">{KIND_META[item.kind].hint}</span>
        </span>
        <Icon name="grip" size={14} class="text-mist-400 opacity-0 transition group-hover:opacity-100" />
      </button>
    {/each}
  </div>

  <div class="mt-auto border-t border-ink-700 px-4 py-3 text-[11px] leading-relaxed text-mist-400">
    <div class="flex flex-wrap items-center gap-x-2 gap-y-1">
      <span><span class="kbd">⌫</span> delete</span>
      <span><span class="kbd">⌘Z</span> undo</span>
      <span><span class="kbd">Space</span> pan</span>
      <span><span class="kbd">F</span> fit</span>
    </div>
  </div>
</aside>
