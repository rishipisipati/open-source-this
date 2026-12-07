<script lang="ts">
  import type { Snippet } from 'svelte';
  import { fly, fade } from 'svelte/transition';
  import { trap } from './trap';
  import Icon from './Icon.svelte';

  let {
    open,
    title,
    subtitle,
    onclose,
    children,
    footer,
    width = 480,
    returnTo = null,
    labelledby,
  }: {
    open: boolean;
    title: string;
    subtitle?: Snippet;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    width?: number;
    returnTo?: HTMLElement | null;
    labelledby?: string;
  } = $props();
  const id = `drawer-${Math.random().toString(36).slice(2, 8)}`;
  const reduce = typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  const phone = typeof matchMedia !== 'undefined' && matchMedia('(max-width: 639.98px)').matches;
</script>

{#if open}
  <div class="fixed inset-0 z-40">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class="absolute inset-0 bg-black/40"
      onclick={onclose}
      transition:fade={{ duration: reduce ? 0 : 120 }}
    ></div>
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby={labelledby ?? id}
      tabindex="-1"
      class="panel"
      style="--w:{width}px"
      use:trap={{ onclose, returnTo }}
      transition:fly={phone ? { y: 40, duration: reduce ? 0 : 160 } : { x: 40, duration: reduce ? 0 : 160 }}
    >
      <div class="handle" aria-hidden="true"></div>
      <header class="flex items-start justify-between gap-3 border-b border-border px-5 py-4">
        <div class="min-w-0">
          <h2 {id} class="text-[15px] font-semibold break-words">{title}</h2>
          {#if subtitle}<div class="mt-1 text-xs text-muted">{@render subtitle()}</div>{/if}
        </div>
        <button class="btn btn-ghost btn-icon shrink-0" aria-label="Close" onclick={onclose}>
          <Icon name="x" />
        </button>
      </header>
      <div class="flex-1 overflow-y-auto px-5 py-4">{@render children()}</div>
      {#if footer}
        <footer class="flex flex-wrap items-center gap-2 border-t border-border px-5 py-3">
          {@render footer()}
        </footer>
      {/if}
    </div>
  </div>
{/if}

<style>
  .panel {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(var(--w), 100vw);
    background: var(--h-surface);
    border-left: 1px solid var(--h-border);
    box-shadow: var(--h-shadow-3);
    display: flex;
    flex-direction: column;
    outline: none;
  }
  .handle {
    display: none;
  }
  @media (max-width: 639.98px) {
    .panel {
      top: auto;
      left: 0;
      width: 100%;
      height: 92dvh;
      border-left: 0;
      border-top: 1px solid var(--h-border);
      border-radius: 14px 14px 0 0;
      padding-bottom: env(safe-area-inset-bottom);
    }
    .handle {
      display: block;
      width: 36px;
      height: 4px;
      border-radius: 4px;
      background: var(--h-border-strong);
      margin: 8px auto 0;
    }
  }
</style>
