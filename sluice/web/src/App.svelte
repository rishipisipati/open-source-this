<script lang="ts">
  import Canvas from './lib/components/Canvas.svelte';
  import Icon from './lib/components/Icon.svelte';
  import Inspector from './lib/components/Inspector.svelte';
  import RunView from './lib/components/RunView.svelte';
  import Sidebar from './lib/components/Sidebar.svelte';
  import Simulator from './lib/components/Simulator.svelte';
  import TopBar from './lib/components/TopBar.svelte';
  import { detectRuntime, type Runtime } from './lib/runtime';
  import { studio } from './lib/studio.svelte';

  let canvas = $state<ReturnType<typeof Canvas>>();
  let runtime = $state<Runtime | null>(null);
  let sheetOpen = $state(false);
  $effect(() => {
    if (studio.mode === 'simulate' || studio.selection) sheetOpen = true;
  });

  detectRuntime().then((r) => (runtime = r));

  // Persist the library (debounced) whenever anything in it changes.
  $effect(() => {
    const json = JSON.stringify(studio.processes);
    const t = setTimeout(() => studio.persist(), 250);
    void json;
    return () => clearTimeout(t);
  });

  // Leaving simulate mode clears the highlighted path.
  $effect(() => {
    if (studio.mode !== 'simulate') studio.clearTrail();
  });

  function onkeydown(e: KeyboardEvent) {
    const typing = (e.target as HTMLElement).closest('input,textarea,select,[contenteditable]');
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === 'z' && !typing && studio.mode === 'design') {
      e.preventDefault();
      if (e.shiftKey) studio.redo();
      else studio.undo();
      return;
    }
    if (typing || mod) return;
    if ((e.key === 'Delete' || e.key === 'Backspace') && studio.mode === 'design' && studio.selection) {
      e.preventDefault();
      studio.deleteSelection();
    } else if (e.key === 'Escape') {
      studio.selection = null;
    } else if (e.key === 'f' || e.key === 'F') {
      studio.fitRequested++;
    } else if (e.key === '1') studio.mode = 'design';
    else if (e.key === '2') studio.mode = 'simulate';
    else if (e.key === '3') studio.mode = 'run';
    else if (e.key.startsWith('Arrow') && studio.selectedNode && studio.mode === 'design') {
      e.preventDefault();
      const n = studio.selectedNode;
      const d = e.shiftKey ? 50 : 10;
      studio.checkpoint();
      if (e.key === 'ArrowLeft') n.x -= d;
      if (e.key === 'ArrowRight') n.x += d;
      if (e.key === 'ArrowUp') n.y -= d;
      if (e.key === 'ArrowDown') n.y += d;
      studio.touch();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="flex h-full flex-col">
  <TopBar {runtime} />
  <div class="flex min-h-0 flex-1">
    <div class="hidden md:flex">
      <Sidebar onadd={(k) => canvas?.addAtCenter(k)} />
    </div>
    {#if studio.mode === 'run'}
      {#if runtime}
        <RunView {runtime} />
      {:else}
        <div class="grid flex-1 place-items-center text-mist-400">Connecting…</div>
      {/if}
    {:else}
      <main class="relative min-w-0 flex-1">
        <Canvas bind:this={canvas} />
      </main>
      <div
        class="fixed inset-x-0 bottom-0 z-30 flex max-h-[58vh] flex-col rounded-t-2xl border-t border-ink-600 shadow-[0_-20px_40px_-10px_rgba(0,0,0,.7)] transition-transform duration-300 lg:static lg:z-auto lg:max-h-none lg:translate-y-0 lg:rounded-none lg:border-0 lg:shadow-none
        {sheetOpen ? 'translate-y-0' : 'translate-y-[calc(100%-44px)]'}"
      >
        <button
          class="flex h-11 shrink-0 items-center justify-center gap-2 rounded-t-2xl bg-ink-850 text-[12px] font-medium text-mist-300 lg:hidden"
          aria-expanded={sheetOpen}
          onclick={() => (sheetOpen = !sheetOpen)}
        >
          <span class="h-1 w-10 rounded-full bg-ink-600"></span>
          {studio.mode === 'simulate' ? 'Simulator' : 'Inspector'}
        </button>
        <div class="min-h-0 flex-1 overflow-y-auto lg:flex lg:h-full">
          {#if studio.mode === 'simulate'}
            <Simulator />
          {:else}
            <Inspector />
          {/if}
        </div>
      </div>
    {/if}
  </div>
</div>

{#if studio.toast}
  <div
    role="status"
    class="rise fixed bottom-5 left-1/2 z-50 flex -translate-x-1/2 items-center gap-2 rounded-xl border px-3.5 py-2 text-[13px] shadow-2xl backdrop-blur
    {studio.toast.tone === 'err' ? 'border-coral-400/40 bg-ink-800/95 text-coral-400' : 'border-tide-400/30 bg-ink-800/95 text-mist-100'}"
  >
    <Icon name={studio.toast.tone === 'err' ? 'alert' : 'check'} size={15} />
    {studio.toast.msg}
  </div>
{/if}
