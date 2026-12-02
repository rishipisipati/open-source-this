<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  let {
    label,
    onclose,
    header,
    children,
    headingEl = $bindable(null),
  }: {
    label: string;
    onclose: () => void;
    header: Snippet;
    children: Snippet;
    headingEl?: HTMLElement | null;
  } = $props();
</script>

<aside
  aria-label={label}
  class="drawer fixed top-0 right-0 bottom-0 z-40 flex w-(--layout-drawer) max-w-full flex-col border-l border-border bg-surface-raised shadow-lg"
>
  <div class="flex items-start gap-3 border-b border-border px-5 py-4">
    <div class="min-w-0 flex-1">{@render header()}</div>
    <button type="button" class="grid size-7 place-items-center rounded-md text-fg-muted hover:bg-surface-sunken hover:text-fg" aria-label="Close drawer" onclick={onclose}>
      <Icon name="x" />
    </button>
  </div>
  <div class="min-h-0 flex-1 overflow-y-auto">{@render children()}</div>
</aside>
