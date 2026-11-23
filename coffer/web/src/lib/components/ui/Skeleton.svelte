<script lang="ts">
  /** Pulsing placeholder rows that match table row geometry. */
  let { rows = 8, cols = [40, 12, 10, 14, 8] }: { rows?: number; cols?: number[] } = $props();
</script>

<div aria-hidden="true" class="flex flex-col">
  {#each Array.from({ length: rows }, (_, i) => i) as r (r)}
    <div class="flex h-row items-center gap-4 border-b border-line px-3">
      {#each cols as w, c (c)}
        <span class="skeleton h-3 rounded-sm" style="width:{Math.max(4, w - ((r * 7 + c * 3) % 9))}%"></span>
      {/each}
    </div>
  {/each}
</div>
<span class="sr-only" role="status">Loading</span>
