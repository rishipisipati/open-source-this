<script lang="ts">
  import type { ProductCode } from '../api/types';
  import { int, NA } from '../format';

  let {
    gallons,
    capacity,
    safety,
    reorderAt = null,
    product,
    openNow = false,
    size = 'sm',
    showText = true,
  }: {
    gallons: number | null;
    capacity: number;
    safety: number;
    /** gallons at which the reorder window opens (capacity - target drop), drawer only */
    reorderAt?: number | null;
    product: ProductCode;
    /** reorder window open: headroom is deliverable ullage (hatched) */
    openNow?: boolean;
    size?: 'sm' | 'lg';
    showText?: boolean;
  } = $props();

  const pct = $derived(gallons == null || capacity <= 0 ? 0 : Math.max(0, Math.min(100, Math.round((gallons / capacity) * 100))));
  const safetyPct = $derived(capacity > 0 ? (safety / capacity) * 100 : 0);
  const reorderPct = $derived(reorderAt != null && capacity > 0 ? (reorderAt / capacity) * 100 : null);
  const fill = $derived(
    gallons != null && gallons < safety ? 'var(--u-danger)' : openNow ? 'var(--u-warn)' : `var(--u-prod-${product})`,
  );
  const text = $derived(gallons == null ? `${NA} / ${int(capacity)} gal` : `${int(gallons)} / ${int(capacity)} gal  ${pct}%`);
</script>

<div class="flex items-center gap-2 {size === 'lg' ? 'flex-col items-stretch' : ''}">
  <div
    class="u-gauge {size === 'lg' ? 'h-3.5' : 'h-2'} {openNow ? 'u-gauge-hatch' : ''} {size === 'sm' ? 'w-24 shrink-0' : 'w-full'}"
    role="img"
    aria-label="{text}{openNow ? ', deliverable ullage' : ''}, safety {Math.round(safetyPct)}%"
  >
    <span class="u-gauge-fill" style="width: {pct}%; background: {fill}"></span>
    <span class="u-gauge-tick" style="left: {safetyPct}%" title="safety {Math.round(safetyPct)}%"></span>
    {#if reorderPct != null}<span class="u-gauge-tick u-gauge-tick-dash" style="left: {reorderPct}%" title="reorder level"></span>{/if}
  </div>
  {#if showText}
    <span class="num whitespace-pre text-xs text-ink-2" aria-hidden="true">{text}</span>
  {/if}
  {#if size === 'lg'}
    <span class="text-2xs text-ink-3">safety {Math.round(safetyPct)}%{#if reorderPct != null} · reorder level {Math.round(reorderPct)}% (dashed){/if}</span>
  {/if}
</div>
