<script lang="ts">
  /** Series colour chip. index 0–7 → viz-1..8; 'pool' hatched; null → "Other" grey. */
  let { index, size = 10 }: { index: number | 'pool' | null; size?: number } = $props();
</script>

{#if index === 'pool'}
  <span class="swatch swatch-pool" style="width:{size}px;height:{size}px" aria-hidden="true"></span>
{:else if index === null || index > 7}
  <span class="swatch swatch-other" style="width:{size}px;height:{size}px" aria-hidden="true"></span>
{:else}
  <span class="swatch" style="width:{size}px;height:{size}px;background:var(--color-viz-{index + 1})" aria-hidden="true"></span>
{/if}
