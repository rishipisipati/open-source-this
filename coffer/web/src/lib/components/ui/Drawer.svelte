<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount, tick } from 'svelte';
  import Button from './Button.svelte';
  import { pushLayer } from '../../layers';

  let {
    title,
    subtitle = '',
    onclose,
    header,
    children,
    footer,
  }: {
    title: string;
    subtitle?: string;
    onclose: () => void;
    header?: Snippet;
    children: Snippet;
    footer?: Snippet;
  } = $props();

  const id = `drawer-${Math.random().toString(36).slice(2, 8)}`;
  let root: HTMLElement | null = $state(null);

  onMount(() => {
    const opener = document.activeElement as HTMLElement | null;
    const pop = pushLayer(() => onclose());
    void tick().then(() => root?.querySelector<HTMLElement>('[data-autofocus]')?.focus() ?? root?.focus());
    return () => {
      pop();
      if (opener && document.body.contains(opener)) opener.focus();
    };
  });
</script>

<div
  bind:this={root}
  role="dialog"
  aria-modal="false"
  aria-labelledby="{id}-title"
  tabindex="-1"
  class="slide-in fixed top-(--size-topbar) right-0 bottom-0 z-30 flex w-drawer max-w-full flex-col border-l border-line bg-raised shadow-drawer focus:outline-none"
>
  <header class="flex items-start gap-2 border-b border-line px-4 pt-3 pb-3">
    <div class="min-w-0 flex-1">
      <h2 id="{id}-title" class="truncate font-display text-lg font-semibold text-ink">{title}</h2>
      {#if subtitle}<p class="truncate font-mono text-xs text-muted" title={subtitle}>{subtitle}</p>{/if}
      {@render header?.()}
    </div>
    <Button variant="ghost" icon="x" label="Close" onclick={onclose} />
  </header>
  <div class="min-h-0 flex-1 overflow-y-auto">
    {@render children()}
  </div>
  {#if footer}
    <footer class="flex items-center justify-end gap-2 border-t border-line bg-raised px-4 py-3">{@render footer()}</footer>
  {/if}
</div>
