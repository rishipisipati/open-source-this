<script lang="ts">
  /** Mono "equation" block for why panels: rows of [label, value]. */
  let { rows, label }: { rows: [string, string][]; label?: string } = $props();
</script>

<dl class="u-eq num" aria-label={label}>
  {#each rows as [k, v], i (i)}
    <div class="flex justify-between gap-4"><dt class="text-ink-2">{k}</dt><dd class="text-right text-ink">{v}</dd></div>
  {/each}
</dl>
