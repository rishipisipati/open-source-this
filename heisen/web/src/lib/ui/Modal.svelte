<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { trap } from './trap';

  let {
    open,
    title,
    onclose,
    children,
    actions,
  }: { open: boolean; title: string; onclose: () => void; children?: Snippet; actions: Snippet } = $props();
  const id = `modal-${Math.random().toString(36).slice(2, 8)}`;
  const reduce = typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
</script>

{#if open}
  <div class="fixed inset-0 z-50 grid place-items-center p-4">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class="absolute inset-0 bg-black/40"
      onclick={onclose}
      transition:fade={{ duration: reduce ? 0 : 120 }}
    ></div>
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby={id}
      tabindex="-1"
      class="relative w-full max-w-[420px] rounded-[10px] border border-border bg-surface p-5 shadow-3 outline-none"
      use:trap={{ onclose }}
      transition:scale={{ start: 0.97, duration: reduce ? 0 : 120 }}
    >
      <h2 {id} class="text-[15px] font-semibold">{title}</h2>
      {#if children}<div class="mt-2 text-sm text-muted">{@render children()}</div>{/if}
      <div class="mt-5 flex flex-wrap justify-end gap-2">{@render actions()}</div>
    </div>
  </div>
{/if}
