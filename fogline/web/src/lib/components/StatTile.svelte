<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    label: string;
    value: string;
    unit?: string;
    context?: string;
    /** Delta vs a baseline, already formatted; `good` decides the colour. */
    delta?: { text: string; dir: 'up' | 'down' | 'flat'; good: boolean } | null;
    /** True when there is no baseline: shows "no benchmark yet". */
    noBenchmark?: boolean;
    size?: 'lg' | 'md';
    extra?: Snippet;
  }
  let { label, value, unit, context, delta = null, noBenchmark = false, size = 'lg', extra }: Props = $props();
</script>

<div role="group" aria-label={label} class="flex min-w-0 flex-col rounded-lg border border-line bg-surface p-4">
  <span class="label">{label}</span>
  <div class="mt-1 flex flex-wrap items-baseline gap-x-2 gap-y-1">
    <span class="num font-semibold tracking-tight {size === 'lg' ? 'text-2xl sm:text-3xl' : 'text-2xl'}">{value}</span>
    {#if unit}<span class="text-base text-muted">{unit}</span>{/if}
    {#if delta}
      <span
        class="num inline-flex items-center gap-1 rounded-sm px-1.5 py-0.5 text-xs font-semibold {delta.good
          ? 'bg-good-bg text-good'
          : 'bg-bad-bg text-bad'}"
      >
        <span aria-hidden="true">{delta.dir === 'up' ? '▲' : delta.dir === 'down' ? '▼' : '■'}</span>{delta.text}
      </span>
    {/if}
  </div>
  {#if context}<p class="num mt-1 text-sm text-muted">{context}</p>{/if}
  {#if noBenchmark}<p class="mt-1 text-sm text-muted">no benchmark yet</p>{/if}
  {@render extra?.()}
</div>
