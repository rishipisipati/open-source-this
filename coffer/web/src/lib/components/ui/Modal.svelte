<script lang="ts">
  import type { Snippet } from 'svelte';
  import { onMount, tick } from 'svelte';
  import { pushLayer } from '../../layers';
  import { trapTab } from './focus';

  let {
    title,
    onclose,
    wide = false,
    children,
    footer,
    initialFocus = '[data-autofocus]',
    onsubmit,
  }: {
    title: string;
    onclose: () => void;
    wide?: boolean;
    children: Snippet;
    footer?: Snippet;
    initialFocus?: string;
    /** When set, the body is a form and Enter submits. */
    onsubmit?: () => void;
  } = $props();

  const id = `modal-${Math.random().toString(36).slice(2, 8)}`;
  let root: HTMLElement | null = $state(null);

  onMount(() => {
    const opener = document.activeElement as HTMLElement | null;
    const pop = pushLayer(() => onclose());
    void tick().then(() => {
      const el = root?.querySelector<HTMLElement>(initialFocus) ?? root?.querySelector<HTMLElement>('[data-cancel]');
      (el ?? root)?.focus();
    });
    return () => {
      pop();
      if (opener && document.body.contains(opener)) opener.focus();
    };
  });
</script>

<div class="fade-in fixed inset-0 z-50 flex items-start justify-center bg-black/40 px-4 pt-[12vh]" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) onclose(); }}>
  <div
    bind:this={root}
    role="dialog"
    aria-modal="true"
    aria-labelledby="{id}-title"
    tabindex="-1"
    class="flex max-h-[76vh] w-full flex-col rounded-lg border border-line bg-raised shadow-pop focus:outline-none {wide ? 'max-w-140' : 'max-w-120'}"
    onkeydown={(e) => root && trapTab(e, root)}
  >
    <h2 id="{id}-title" class="px-5 pt-4 pb-2 font-display text-lg font-semibold text-ink">{title}</h2>
    {#if onsubmit}
      <form
        class="flex min-h-0 flex-1 flex-col"
        onsubmit={(e) => {
          e.preventDefault();
          onsubmit();
        }}
      >
        <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-4">{@render children()}</div>
        {#if footer}<div class="flex items-center justify-end gap-2 border-t border-line px-5 py-3">{@render footer()}</div>{/if}
      </form>
    {:else}
      <div class="min-h-0 flex-1 overflow-y-auto px-5 pb-4">{@render children()}</div>
      {#if footer}<div class="flex items-center justify-end gap-2 border-t border-line px-5 py-3">{@render footer()}</div>{/if}
    {/if}
  </div>
</div>
