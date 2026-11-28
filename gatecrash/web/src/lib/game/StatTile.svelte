<script lang="ts">
  let { label, value, sub }: { label: string; value: string; sub?: string } = $props();
</script>

<div class="u-card flex flex-col gap-1 px-4 py-3">
  <span class="text-xs font-semibold tracking-wide text-ink-2 uppercase">{label}</span>
  <span class="hud-num text-2xl text-ink">{value}</span>
  {#if sub}<span class="text-xs text-ink-2">{sub}</span>{/if}
</div>
