<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import { layers } from '../stores/layers.svelte';
  import { trapTab } from './focus';
  import Icon from './Icon.svelte';

  let {
    title,
    onclose,
    children,
    footer,
    width = 440,
    initialFocus,
    describedby
  }: {
    title: string;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    width?: number;
    /** CSS selector inside the modal for the safest control */
    initialFocus?: string;
    describedby?: string;
  } = $props();

  let box: HTMLDivElement | null = $state(null);
  const id = `m-${Math.random().toString(36).slice(2, 8)}`;

  onMount(() => {
    const prev = document.activeElement as HTMLElement | null;
    const layer = layers.push(() => onclose(), true);
    const target = (initialFocus && box?.querySelector<HTMLElement>(initialFocus)) || box;
    target?.focus();
    return () => {
      layers.remove(layer);
      if (prev && document.contains(prev)) prev.focus();
    };
  });
</script>

<div class="scrim" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onclose()}>
  <div
    bind:this={box}
    class="modal"
    style="width: min({width}px, calc(100vw - 32px))"
    role="dialog"
    aria-modal="true"
    aria-labelledby="{id}-t"
    aria-describedby={describedby}
    tabindex="-1"
    onkeydown={(e) => box && trapTab(e, box)}
  >
    <header>
      <h2 id="{id}-t">{title}</h2>
      <button type="button" class="x" aria-label="Close" onclick={onclose}><Icon name="x" /></button>
    </header>
    <div class="body">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .scrim {
    position: fixed; inset: 0; background: var(--scrim); z-index: var(--z-modal); display: grid; place-items: start center;
    padding-top: 14vh; animation: fade-in var(--duration-fast) var(--ease-out);
  }
  .modal {
    background: var(--surface); border-radius: var(--radius-lg); box-shadow: var(--shadow-3); display: flex; flex-direction: column;
    max-height: 76vh; animation: pop-in var(--duration-base) var(--ease-out);
  }
  .modal:focus { outline: none; }
  header { display: flex; align-items: center; padding: 16px 16px 8px 20px; }
  h2 { font-size: var(--text-base); font-weight: 600; margin: 0; flex: 1; }
  .x { all: unset; cursor: pointer; display: grid; place-items: center; width: 28px; height: 28px; border-radius: var(--radius-sm); color: var(--fg-subtle-text); }
  .x:hover { background: var(--surface-2); color: var(--fg); }
  .x:focus-visible { outline: 2px solid var(--focus-ring); }
  .body { padding: 4px 20px 16px; overflow-y: auto; color: var(--fg-muted); min-height: 0; }
  footer { display: flex; justify-content: flex-end; gap: 8px; padding: 12px 20px 16px; border-top: 1px solid var(--line); }
</style>
