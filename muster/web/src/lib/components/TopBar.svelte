<script lang="ts">
  import type { Snippet } from 'svelte';
  import { ui } from '../stores/ui.svelte';
  import Icon from './Icon.svelte';

  let { title, children, actions }: { title: string; children?: Snippet; actions?: Snippet } = $props();
  let utc = $state(false);
  let now = $state(new Date());
  $effect(() => {
    const t = setInterval(() => (now = new Date()), 1000);
    return () => clearInterval(t);
  });
  const isMac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);
  const clock = $derived(
    utc
      ? now.toISOString().slice(11, 19) + ' UTC'
      : now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false })
  );
</script>

<header class="top">
  <h1>{title}</h1>
  {#if children}<div class="filters">{@render children()}</div>{/if}
  <div class="right">
    {#if actions}{@render actions()}{/if}
    <button type="button" class="search" onclick={() => (ui.paletteOpen = true)} aria-keyshortcuts={isMac ? 'Meta+K' : 'Control+K'}>
      <Icon name="search" size={14} />
      <span>Search devices, pages, actions</span>
      <kbd>{isMac ? '⌘K' : 'Ctrl K'}</kbd>
    </button>
    <button type="button" class="clock mono" onclick={() => (utc = !utc)} title="Toggle UTC / local time" aria-label="Time {clock}, toggle UTC or local">{clock}</button>
  </div>
</header>

<style>
  .top { height: var(--spacing-topbar); flex-shrink: 0; display: flex; align-items: center; gap: 10px; padding: 0 20px; border-bottom: 1px solid var(--line); background: var(--surface); min-width: 0; }
  h1 { font-size: 15px; font-weight: 600; margin: 0 8px 0 0; white-space: nowrap; }
  .filters { display: flex; align-items: center; gap: 8px; flex-shrink: 0; flex-wrap: nowrap; }
  .right { margin-left: auto; display: flex; align-items: center; gap: 10px; flex: 1 1 auto; justify-content: flex-end; min-width: 0; }
  .search { all: unset; box-sizing: border-box; cursor: text; height: 28px; flex: 0 1 290px; min-width: 120px; display: inline-flex; align-items: center; gap: 8px; padding: 0 6px 0 10px; border: 1px solid var(--line-strong); border-radius: var(--radius-sm); background: var(--surface); color: var(--fg-subtle-text); font-size: 12.5px; white-space: nowrap; }
  .search span { flex: 1; overflow: hidden; text-overflow: ellipsis; }
  .search:hover { border-color: var(--fg-subtle-text); }
  .search:focus-visible { outline: 2px solid var(--focus-ring); }
  .clock { all: unset; cursor: pointer; font-family: var(--font-mono); font-size: 12px; color: var(--fg-muted); padding: 2px 4px; border-radius: var(--radius-sm); white-space: nowrap; }
  .clock:focus-visible { outline: 2px solid var(--focus-ring); }
  @media (max-width: 1499px) { .clock { display: none; } }
  @media (max-width: 900px) { .search span { display: none; } .search { flex: 0 0 auto; min-width: 0; } }
</style>
