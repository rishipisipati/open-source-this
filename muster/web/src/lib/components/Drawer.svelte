<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import { layers } from '../stores/layers.svelte';
  import { trapTab } from './focus';
  import Icon from './Icon.svelte';

  let {
    label,
    onclose,
    header,
    children,
    footer,
    modal = true,
    returnFocus = null
  }: {
    label: string;
    onclose: () => void;
    header: Snippet;
    children: Snippet;
    footer?: Snippet;
    /** Fleet uses a non-modal drawer so the grid stays live and clickable */
    modal?: boolean;
    returnFocus?: HTMLElement | null;
  } = $props();

  let panel: HTMLElement | null = $state(null);
  let head: HTMLElement | null = $state(null);

  onMount(() => {
    const prev = returnFocus ?? (document.activeElement as HTMLElement | null);
    const layer = layers.push(() => onclose(), modal);
    head?.focus();
    return () => {
      layers.remove(layer);
      const back = returnFocus ?? prev;
      if (back && document.contains(back)) back.focus();
    };
  });
</script>

{#if modal}<div class="scrim" role="presentation" onpointerdown={onclose}></div>{/if}
<div
  bind:this={panel}
  class="drawer"
  role="dialog"
  aria-modal={modal ? 'true' : 'false'}
  aria-label={label}
  tabindex="-1"
  onkeydown={(e) => modal && panel && trapTab(e, panel)}
>
  <header bind:this={head} tabindex="-1">
    <div class="hcontent">{@render header()}</div>
    <button type="button" class="x" aria-label="Close" onclick={onclose}><Icon name="x" /></button>
  </header>
  <div class="body">{@render children()}</div>
  {#if footer}<footer>{@render footer()}</footer>{/if}
</div>

<style>
  .scrim { position: fixed; inset: 0; background: var(--scrim); z-index: var(--z-drawer); animation: fade-in var(--duration-base); }
  .drawer {
    position: fixed; top: 0; right: 0; bottom: 0; width: min(var(--spacing-drawer), 100vw); background: var(--surface);
    box-shadow: var(--shadow-3); z-index: calc(var(--z-drawer) + 1); display: flex; flex-direction: column;
    border-left: 1px solid var(--line); animation: drawer-in var(--duration-base) var(--ease-out);
  }
  header { display: flex; align-items: center; gap: 8px; padding: 0 12px 0 20px; min-height: 56px; border-bottom: 1px solid var(--line); }
  header:focus { outline: none; }
  header:focus-visible { box-shadow: inset 0 0 0 2px var(--focus-ring); }
  .hcontent { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; }
  .x { all: unset; cursor: pointer; display: grid; place-items: center; width: 28px; height: 28px; border-radius: var(--radius-sm); color: var(--fg-subtle-text); }
  .x:hover { background: var(--surface-2); color: var(--fg); }
  .x:focus-visible { outline: 2px solid var(--focus-ring); }
  .body { flex: 1; overflow-y: auto; padding: 16px 20px; min-height: 0; }
  footer { border-top: 1px solid var(--line); padding: 12px 20px; display: flex; gap: 8px; }
</style>
