<script lang="ts">
  import type { Component, Snippet } from 'svelte';

  interface Props {
    icon?: Component<{ size?: number; strokeWidth?: number }>;
    title: string;
    body?: string;
    actions?: Snippet;
    compact?: boolean;
  }
  let { icon: Icon, title, body, actions, compact = false }: Props = $props();
</script>

<div class="flex flex-col items-center px-6 text-center {compact ? 'py-8' : 'pt-12 pb-14'}">
  {#if Icon}
    <span class="mb-3 grid size-10 place-items-center rounded-md border border-border bg-surface-raised text-text-muted">
      <Icon size={20} strokeWidth={1.6} />
    </span>
  {/if}
  <p class="display-lg text-text">{title}</p>
  {#if body}<p class="mt-1.5 max-w-[46ch] text-sm text-text-muted">{body}</p>{/if}
  {#if actions}<div class="mt-4 flex flex-wrap items-center justify-center gap-2">{@render actions()}</div>{/if}
</div>
