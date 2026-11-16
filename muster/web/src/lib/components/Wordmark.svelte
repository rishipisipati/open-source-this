<script lang="ts">
  let { size = 15, showText = true }: { size?: number; showText?: boolean } = $props();
</script>

<span class="wm" style="font-size: {size}px">
  <span class="glyph" aria-hidden="true">{#each Array(9) as _, i (i)}<i class:hot={i === 5}></i>{/each}</span>
  {#if showText}<span>muster</span>{/if}
</span>

<style>
  .wm { display: inline-flex; align-items: center; gap: 9px; font-weight: 600; letter-spacing: -0.01em; color: var(--fg); }
  .glyph { display: grid; grid-template-columns: repeat(3, 4px); gap: 2px; }
  i { width: 4px; height: 4px; border-radius: 1px; background: var(--health-0); }
  i.hot { background: var(--health-4); }
</style>
