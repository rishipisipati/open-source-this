<script lang="ts">
  import type { Snippet } from 'svelte';
  import Sparkline from './Sparkline.svelte';
  let {
    label,
    tone,
    value,
    series = [],
    loading = false,
    delta,
  }: {
    label: string;
    tone: string;
    value: string;
    series?: number[];
    loading?: boolean;
    delta?: Snippet;
  } = $props();
</script>

<section class="card relative min-w-0 px-4 pt-3 pb-3" aria-label={label}>
  <div class="caps flex items-center gap-2">
    <i class="inline-block size-2 rounded-[2px]" style="background:var(--h-{tone})" aria-hidden="true"
    ></i>{label}
  </div>
  {#if loading}
    <div class="sk mt-2 h-[30px] w-20"></div>
    <div class="sk mt-2 h-3 w-40"></div>
  {:else}
    <div class="mono mt-1 text-[30px] leading-[38px] font-medium tracking-[-0.02em]">{value}</div>
    <div class="text-xs text-muted sm:truncate">
      {#if delta}{@render delta()}{/if}
    </div>
    <div class="absolute top-3 right-4 hidden sm:block">
      <Sparkline values={series} {tone} label="{label}, daily trend" />
    </div>
  {/if}
</section>
