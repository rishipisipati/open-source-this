<script lang="ts">
  import { decimal } from '../format';
  let { value, label = 'Predicted score' }: { value: number | null | undefined; label?: string } = $props();
</script>

{#if value != null}
  <span class="inline-flex items-center gap-1.5">
    <span role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={1} aria-valuenow={value} class="relative block h-1.5 w-12 overflow-hidden rounded-full bg-surface-3">
      <span class="absolute inset-y-0 left-0 bg-chart-1" style="width: {Math.round(value * 100)}%"></span>
    </span>
    <span class="num font-mono text-2xs text-ink-2">{decimal(value, 2)}</span>
  </span>
{/if}
