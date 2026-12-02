<script lang="ts">
  import Sparkline from './Sparkline.svelte';
  import { bps } from '../format';

  let {
    label,
    value,
    deltaBps,
    goodWhenUp = true,
    sparkline,
    href,
    sentence,
  }: {
    label: string;
    value: string;
    deltaBps: number | null;
    goodWhenUp?: boolean;
    sparkline: (number | null)[];
    href: string;
    sentence: string;
  } = $props();

  const good = $derived(deltaBps === null || deltaBps === 0 ? null : deltaBps > 0 === goodWhenUp);
</script>

<a {href} class="group flex items-end justify-between gap-3 rounded-md border border-border bg-surface p-3 hover:border-border-strong">
  <span class="sr-only">{sentence}</span>
  <div class="min-w-0" aria-hidden="true">
    <div class="label">{label}</div>
    <div class="num mt-1 text-2xl leading-tight font-medium text-fg">{value}</div>
    <div class="mt-1 h-5">
      {#if deltaBps !== null}
        <span
          class="num inline-flex items-center gap-1 rounded-sm px-1.5 text-xs
            {good === null ? 'bg-surface-sunken text-fg-muted' : good ? 'bg-success-subtle text-success-fg' : 'bg-danger-subtle text-danger-fg'}"
        >
          {deltaBps > 0 ? '↑' : deltaBps < 0 ? '↓' : '→'}
          {bps(deltaBps, 'pct', true)}
        </span>
        <span class="text-xs text-fg-muted">vs prior 30d</span>
      {:else}
        <span class="text-xs text-fg-muted">No prior period</span>
      {/if}
    </div>
  </div>
  <span aria-hidden="true"><Sparkline series={[{ values: sparkline }]} width={84} height={32} /></span>
</a>
