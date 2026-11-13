<script lang="ts">
  /** Single 100% stacked bar (Overview, Cap table header). The table below is its legend. */
  import { cssFill, type Segment } from './series';

  interface Props {
    segments: Segment[];
    label: string;
    selected?: string | null;
    height?: number;
    onselect?: (key: string) => void;
  }
  let { segments, label, selected = null, height = 28, onselect }: Props = $props();
  let width = $state(0);
  let hover = $state<Segment | null>(null);
  let hoverX = $state(0);
  const summary = $derived(`${label}: ` + segments.map((s) => `${s.label} ${s.valueText}`).join(', '));
</script>

<div class="relative" bind:clientWidth={width}>
  <div class="flex w-full gap-px overflow-hidden rounded-xs" style="height:{height}px" role="img" aria-label={summary}>
    {#each segments.filter((s) => s.frac > 0) as s (s.key)}
      {@const px = s.frac * width}
      <div
        class="seg relative flex min-w-[2px] items-center overflow-hidden rounded-xs {s.color === 'pool' ? 'hatch-pool' : ''} {selected === s.key ? 'sel' : ''} {onselect ? 'cursor-pointer' : ''}"
        style="flex:{s.frac} 1 0;{cssFill(s.color)}"
        onmouseenter={(e) => {
          hover = s;
          hoverX = (e.currentTarget as HTMLElement).offsetLeft + (e.currentTarget as HTMLElement).offsetWidth / 2;
        }}
        onmouseleave={() => (hover = null)}
        onclick={() => onselect?.(s.key)}
        role="presentation"
      >
        {#if px >= 50 && s.color !== 'pool'}
          <span class="on-viz-label num truncate text-2xs font-medium">{s.valueText}</span>
        {:else if px >= 50}
          <span class="num truncate px-1.5 text-2xs font-medium text-text">{s.valueText}</span>
        {/if}
      </div>
    {/each}
  </div>
  {#if hover}
    <div
      class="pointer-events-none absolute top-full z-20 mt-1.5 -translate-x-1/2 rounded-sm border border-border bg-surface-raised px-2.5 py-1.5 text-xs whitespace-nowrap shadow-md"
      style="left:{Math.min(Math.max(hoverX, 80), width - 80)}px"
      aria-hidden="true"
    >
      <span class="font-semibold">{hover.label}</span>
      <span class="num ml-2">{hover.valueText}</span>
      {#if hover.sub}<span class="block text-text-muted">{hover.sub}</span>{/if}
    </div>
  {/if}
</div>

<style>
  .seg {
    transition: flex-grow var(--duration-base) var(--ease-out);
  }
  .seg.sel {
    box-shadow: inset 0 0 0 1.5px var(--color-text);
  }
</style>
