<script lang="ts">
  import type { Snippet } from 'svelte';
  import { focustrap } from '../focustrap';
  import Icon from './Icon.svelte';

  interface Props {
    title: string;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
  }
  let { title, onclose, children, footer }: Props = $props();
  const id = `drw-${Math.random().toString(36).slice(2, 9)}`;
</script>

<div class="fixed inset-0 z-40">
  <button type="button" class="scrim absolute inset-0 cursor-default" tabindex="-1" aria-label="Close panel" onclick={onclose}></button>
  <div role="dialog" aria-modal="true" aria-labelledby={id} class="drawer-in absolute inset-y-0 right-0 flex w-full max-w-md flex-col border-l border-border bg-surface shadow-lg" use:focustrap={onclose}>
    <header class="flex items-center justify-between gap-4 border-b border-border px-6 py-4">
      <h2 {id} class="font-display text-xl font-extrabold">{title}</h2>
      <button type="button" class="icon-btn" aria-label="Close" onclick={onclose} data-autofocus><Icon name="close" /></button>
    </header>
    <div class="flex-1 overflow-y-auto px-6 py-5">{@render children()}</div>
    {#if footer}<footer class="flex justify-end gap-2 border-t border-border px-6 py-4">{@render footer()}</footer>{/if}
  </div>
</div>
