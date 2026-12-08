<script lang="ts">
  import type { Snippet } from 'svelte';
  interface Props {
    label: string;
    head: Snippet;
    body: Snippet;
    maxHeight?: string;
    class?: string;
  }
  let { label, head, body, maxHeight, class: cls = '' }: Props = $props();
</script>

<!-- Scrolls inside its own container (sideways at 390 px), header sticky. -->
<div class="overflow-auto rounded-lg border border-line bg-surface {cls}" style={maxHeight ? `max-height:${maxHeight}` : undefined}>
  <table class="w-full border-collapse text-sm" aria-label={label}>
    <thead
      class="sticky top-0 z-10 bg-surface text-left text-xs font-semibold tracking-wide text-muted uppercase [&_th]:h-9 [&_th]:border-b [&_th]:border-line [&_th]:px-3 [&_th]:font-semibold [&_th]:whitespace-nowrap"
    >
      {@render head()}
    </thead>
    <tbody class="[&_td]:h-10 [&_td]:px-3 [&_td]:whitespace-nowrap [&_tr]:border-b [&_tr]:border-line [&_tr:last-child]:border-b-0">
      {@render body()}
    </tbody>
  </table>
</div>
