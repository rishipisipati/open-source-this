<script lang="ts">
  import type { Runtime } from '../runtime';
  import { studio, type Mode } from '../studio.svelte';
  import Icon from './Icon.svelte';

  let { runtime }: { runtime: Runtime | null } = $props();
  let fileInput = $state<HTMLInputElement>();

  const MODES: { id: Mode; label: string; icon: string; key: string }[] = [
    { id: 'design', label: 'Design', icon: 'pencil', key: '1' },
    { id: 'simulate', label: 'Simulate', icon: 'sim', key: '2' },
    { id: 'run', label: 'Run', icon: 'run', key: '3' }
  ];

  async function onFile(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    if (f) studio.importJson(await f.text());
    (e.currentTarget as HTMLInputElement).value = '';
  }
</script>

<header class="relative z-20 flex h-14 shrink-0 items-center gap-4 border-b border-ink-700 bg-ink-950/70 px-4 backdrop-blur">
  <a href="/" class="flex items-center gap-2.5" aria-label="Sluice home" onclick={(e) => e.preventDefault()}>
    <svg width="28" height="28" viewBox="0 0 32 32" aria-hidden="true">
      <rect width="32" height="32" rx="9" fill="#121c31" stroke="#263655" />
      <path d="M8 8v16M24 8v16" stroke="#5eead4" stroke-width="2.6" stroke-linecap="round" />
      <path d="M12 13h8M12 19h8" stroke="#f5b84b" stroke-width="2.6" stroke-linecap="round" />
    </svg>
    <span class="text-[17px] font-bold tracking-tight">sluice</span>
  </a>

  <span class="h-6 w-px bg-ink-700"></span>
  <input
    class="min-w-0 flex-1 truncate rounded-md bg-transparent px-1.5 py-1 text-[14px] font-medium text-mist-100 outline-none hover:bg-ink-800 focus:bg-ink-800 sm:max-w-[260px]"
    aria-label="Process name"
    bind:value={studio.active.name}
    onfocus={() => studio.checkpoint()}
  />

  <nav class="absolute left-1/2 hidden -translate-x-1/2 items-center rounded-xl border border-ink-700 bg-ink-850 p-1 md:flex" aria-label="Mode">
    {#each MODES as m (m.id)}
      {@const on = studio.mode === m.id}
      <button
        class="relative flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-[13px] font-medium transition
          {on ? (m.id === 'simulate' ? 'bg-brass-400/15 text-brass-300' : 'bg-ink-700 text-mist-100') : 'text-mist-400 hover:text-mist-100'}"
        aria-pressed={on}
        title="{m.label} ({m.key})"
        onclick={() => (studio.mode = m.id)}
      >
        <Icon name={m.icon} size={15} />
        {m.label}
      </button>
    {/each}
  </nav>

  <div class="ml-auto flex items-center gap-1">
    {#if studio.mode === 'design'}
      <button class="btn-ghost !px-1.5" aria-label="Undo" title="Undo (⌘Z)" disabled={!studio.canUndo} onclick={() => studio.undo()}><Icon name="undo" /></button>
      <button class="btn-ghost !px-1.5" aria-label="Redo" title="Redo (⇧⌘Z)" onclick={() => studio.redo()}><Icon name="redo" /></button>
      <span class="mx-1 h-5 w-px bg-ink-700"></span>
    {/if}
    <button class="btn-ghost !px-1.5" aria-label="Import process JSON" title="Import .json" onclick={() => fileInput?.click()}><Icon name="upload" /></button>
    <button class="btn-ghost !px-1.5" aria-label="Export process JSON" title="Export .json" onclick={() => studio.exportJson()}><Icon name="download" /></button>
    <input bind:this={fileInput} type="file" accept="application/json,.json" class="hidden" onchange={onFile} />
    <span class="mx-1 h-5 w-px bg-ink-700"></span>
    {#if runtime}
      <span
        class="hidden items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11.5px] lg:flex {runtime.kind === 'server' ? 'border-tide-400/30 text-tide-300' : 'border-ink-600 text-mist-300'}"
        title={runtime.kind === 'server' ? 'Runs execute on the Sluice server and are shared' : 'No server detected — runs execute and persist in this browser'}
      >
        <span class="size-1.5 rounded-full {runtime.kind === 'server' ? 'bg-tide-400' : 'bg-mist-400'}"></span>
        <Icon name={runtime.kind === 'server' ? 'server' : 'laptop'} size={13} />
        {runtime.kind === 'server' ? 'Server engine' : 'Local engine'}
      </span>
    {/if}
  </div>
</header>

<!-- mobile mode switcher -->
<nav class="flex border-b border-ink-700 bg-ink-950 md:hidden" aria-label="Mode">
  {#each MODES as m (m.id)}
    <button class="flex flex-1 items-center justify-center gap-1.5 py-2 text-[13px] {studio.mode === m.id ? 'text-tide-300' : 'text-mist-400'}" onclick={() => (studio.mode = m.id)}>
      <Icon name={m.icon} size={14} />{m.label}
    </button>
  {/each}
</nav>
