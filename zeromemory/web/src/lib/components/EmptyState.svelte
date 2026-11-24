<script lang="ts">
  import type { Snippet } from 'svelte';
  import VesselMark from './VesselMark.svelte';
  let {
    title,
    message,
    action,
    compact = false,
  }: { title?: string; message: string; action?: Snippet; compact?: boolean } = $props();
</script>

<div class="flex flex-col items-center justify-center gap-3 text-center {compact ? 'py-6' : 'py-16'}" data-state="empty">
  <VesselMark size={compact ? 36 : 56} dim />
  {#if title}<p class="font-display text-xl text-ink">{title}</p>{/if}
  <p class="max-w-md text-sm text-ink-2">{message}</p>
  {#if action}{@render action()}{/if}
</div>
