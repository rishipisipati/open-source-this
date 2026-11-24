<script lang="ts">
  import type { HTMLAttributes } from 'svelte/elements';
  import type { Load, Severity } from '../../lib/api/types';
  import { gal, hm, int } from '../../lib/format';
  import RunoutBadge from '../../lib/components/RunoutBadge.svelte';
  import ProductChip from '../../lib/components/ProductChip.svelte';
  import Spinner from '../../lib/components/Spinner.svelte';
  import { destLabel, minutesBetween, urgency } from './board';

  type Props = HTMLAttributes<HTMLDivElement> & {
    load: Load;
    variant: 'tray' | 'lane' | 'ghost';
    nowMs: number;
    /** truck compartments (positions/capacities) for the strip; tray uses the load's own */
    slots?: { position: number; capacity_gal: number | null }[];
    overPositions?: number[];
    outline?: Severity | null;
    selected?: boolean;
    lifted?: boolean;
    pending?: boolean;
    el?: HTMLDivElement | null;
    /** extra context for screen readers, appended to the visible text */
    srLabel?: string;
  };
  let {
    load,
    variant,
    nowMs,
    slots,
    overPositions = [],
    outline = null,
    selected = false,
    lifted = false,
    pending = false,
    el = $bindable(null),
    srLabel,
    class: cls = '',
    style = '',
    ...rest
  }: Props = $props();

  const minsToRunout = $derived(load.earliest_runout_at ? minutesBetween(nowMs, load.earliest_runout_at) : null);
  const strip = $derived.by(() => {
    const used = new Map(load.compartments.map((c) => [c.position, c.gallons]));
    const s = slots && slots.length ? slots : load.compartments.map((c) => ({ position: c.position, capacity_gal: null }));
    return s.map((c) => ({ position: c.position, used: (used.get(c.position) ?? 0) > 0, over: overPositions.includes(c.position) }));
  });
  const DOT: Record<Severity, string> = { green: 'var(--u-ok)', amber: 'var(--u-warn)', red: 'var(--u-danger)' };
  const CHECK: Record<Severity, string> = { green: 'checks pass', amber: 'tight', red: 'fails a check' };
</script>

<div
  bind:this={el}
  class="u-lcard u-lcard-{variant} {outline && outline !== 'green' ? `u-out-${outline}` : ''} {selected ? 'u-sel' : ''} {lifted ? 'u-lifted' : ''} {cls}"
  style="--p: var(--u-prod-{load.product.code}); {style}"
  data-load={load.id}
  {...rest}
>
  {#if variant === 'tray'}
    <div class="flex items-center justify-between gap-2">
      <b class="text-[13px]">{load.code}</b>
      <RunoutBadge severity={urgency(minsToRunout)} minutes={minsToRunout} at={load.earliest_runout_at} />
    </div>
    <div class="num truncate text-xs text-ink">{gal(load.gallons)} · {destLabel(load)}</div>
    <div class="flex items-center justify-between gap-2 text-xs text-ink-2">
      <ProductChip code={load.product.code} name={load.product.name} />
      <span class="truncate text-ink-2">{load.terminal.name}</span>
    </div>
  {:else}
    <b class="truncate pr-4 text-[12.5px] leading-4">{load.code}</b>
    <div class="num truncate text-2xs text-ink-2">{int(load.gallons)} gal · {destLabel(load)}</div>
    {#if load.start_at && variant === 'lane'}<div class="num truncate text-2xs text-ink-2">{hm(load.start_at)}–{hm(load.end_at)}</div>{/if}
    {#if pending}
      <span class="absolute right-1.5 top-1.5 text-accent"><Spinner size={10} label="Saving" /></span>
    {:else if load.check_status}
      <span class="absolute right-2 top-2 h-2 w-2 rounded-full" style="background: {DOT[load.check_status]}" title={CHECK[load.check_status]}></span>
      <span class="sr-only">, {CHECK[load.check_status]}</span>
    {/if}
  {/if}
  {#if srLabel}<span class="sr-only">{srLabel}</span>{/if}
  <div class="u-strip" aria-hidden="true">
    {#each strip as s (s.position)}<i class={s.over ? 'over' : s.used ? 'used' : ''}></i>{/each}
  </div>
</div>

<style>
  .u-lcard {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 2px;
    border: 1px solid var(--u-line-strong);
    border-left: 3px solid var(--p);
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--p) 13%, var(--u-surface));
    user-select: none;
    touch-action: none;
    transition: opacity 120ms, box-shadow 120ms;
  }
  .u-lcard:focus-visible { outline: 2px solid var(--u-focus); outline-offset: 2px; }
  .u-lcard-tray { padding: 8px 10px 8px; gap: 5px; background: color-mix(in srgb, var(--p) 7%, var(--u-surface)); cursor: grab; }
  .u-lcard-lane, .u-lcard-ghost { position: absolute; top: 12px; height: 80px; padding: 6px 8px 0; overflow: hidden; cursor: grab; }
  .u-lcard-ghost { opacity: 0.85; box-shadow: var(--shadow-3); cursor: grabbing; z-index: 8; background: color-mix(in srgb, var(--p) 18%, var(--u-surface)); }
  .u-out-amber { outline: 2px solid var(--u-warn); outline-offset: -1px; }
  .u-out-red { outline: 2px solid var(--u-danger); outline-offset: -1px; }
  .u-sel { outline: 2px solid var(--u-accent); outline-offset: 1px; }
  .u-lifted { opacity: 0.35; }
  .u-strip { display: flex; gap: 2px; margin-top: auto; margin-bottom: 6px; }
  .u-lcard-tray .u-strip { margin-bottom: 0; margin-top: 2px; }
  .u-strip i { flex: 1; height: 5px; border-radius: 1px; background: color-mix(in srgb, var(--p) 22%, transparent); }
  .u-strip i.used { background: var(--p); opacity: 0.85; }
  .u-strip i.over { background: var(--u-danger); opacity: 1; }
</style>
