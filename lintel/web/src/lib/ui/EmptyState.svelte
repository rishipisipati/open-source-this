<script lang="ts">
  import type { Snippet } from 'svelte';
  let { message, children, class: cls = '' }: { message: string; children?: Snippet; class?: string } = $props();
</script>

<div class="flex flex-col items-center justify-center gap-3 px-6 py-12 text-center {cls}">
  <svg width="40" height="32" viewBox="0 0 40 32" aria-hidden="true" class="text-border-strong"><path d="M2 4h36v4H2zM8 8h4v22H8zM28 8h4v22h-4z" fill="currentColor" /></svg>
  <p class="max-w-[48ch] text-sm text-muted">{message}</p>
  {#if children}<div class="flex gap-2">{@render children()}</div>{/if}
</div>
