<script lang="ts">
  import type { Snippet } from 'svelte';
  import { focustrap } from '../focustrap';
  import Icon from './Icon.svelte';

  interface Props {
    title: string;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    width?: string;
    role?: 'dialog' | 'alertdialog';
  }
  let { title, onclose, children, footer, width = 'max-w-lg', role = 'dialog' }: Props = $props();
  const id = `dlg-${Math.random().toString(36).slice(2, 9)}`;
</script>

<div class="fixed inset-0 z-50 flex items-center justify-center p-4">
  <button type="button" class="scrim absolute inset-0 cursor-default" tabindex="-1" aria-label="Close dialog" onclick={onclose}></button>
  <div {role} aria-modal="true" aria-labelledby={id} class="dialog-in relative flex max-h-[90vh] w-full {width} flex-col rounded-lg bg-surface shadow-lg" use:focustrap={onclose}>
    <header class="flex items-center justify-between gap-4 border-b border-border px-6 py-4">
      <h2 {id} class="font-display text-xl font-extrabold">{title}</h2>
      <button type="button" class="icon-btn" aria-label="Close" onclick={onclose}><Icon name="close" /></button>
    </header>
    <div class="overflow-y-auto px-6 py-5">{@render children()}</div>
    {#if footer}<footer class="flex justify-end gap-2 border-t border-border px-6 py-4">{@render footer()}</footer>{/if}
  </div>
</div>
