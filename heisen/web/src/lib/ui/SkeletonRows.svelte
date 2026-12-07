<script lang="ts">
  let { rows = 12, cols = 5 }: { rows?: number; cols?: number } = $props();
</script>

<div class="px-4 py-2" aria-busy="true" aria-label="Loading">
  {#each Array(rows) as _, i (i)}
    <div class="flex h-9 items-center gap-4 border-b border-border last:border-0">
      {#each Array(cols) as _c, j (j)}
        <div class="sk h-3" style="width:{j === 0 ? 34 : 10 + ((i * 7 + j * 13) % 9)}%"></div>
      {/each}
    </div>
  {/each}
</div>
