<script lang="ts">
  import type { Medal } from '../api/types';
  import { medalName } from './speedrun';
  // Medal glyph: hexagon with 1 notch (Bronze), 2 (Silver), 3 points (Gold); Diamond = faceted gem.
  // Never colour alone: the name is always shown (or used as the accessible label when label=false).
  let { medal, size = 40, label = true, shine = false }: { medal: Medal; size?: number; label?: boolean; shine?: boolean } = $props();
  const name = $derived(medalName(medal));
  const hex = 'M20 2 36 11v18L20 38 4 29V11z';
</script>

<span class="inline-flex items-center gap-2" class:shine role={label ? undefined : 'img'} aria-label={label ? undefined : name}>
  <svg width={size} height={size} viewBox="0 0 40 40" aria-hidden="true" class="shrink-0">
    {#if medal === 'diamond'}
      <path d="M8 14 14 5h12l6 9-12 22z" fill="var(--medal-diamond)" stroke="var(--medal-diamond-ink)" stroke-width="1.6" stroke-linejoin="round" />
      <path d="M8 14h24M14 5l6 9 6-9M20 14v22M14 14l6 22 6-22" fill="none" stroke="var(--medal-diamond-ink)" stroke-width="1.1" stroke-linejoin="round" opacity="0.7" />
    {:else if medal}
      <path d={hex} fill="var(--medal-{medal})" stroke="var(--medal-{medal}-ink)" stroke-width="1.6" stroke-linejoin="round" />
      <path d="M20 8 30 13.5v13L20 32 10 26.5v-13z" fill="none" stroke="var(--medal-{medal}-ink)" stroke-width="1" opacity="0.45" />
      {#if medal === 'bronze'}
        <path d="M17 20h6" stroke="var(--medal-bronze-ink)" stroke-width="3" stroke-linecap="round" />
      {:else if medal === 'silver'}
        <path d="M17 17h6M17 23h6" stroke="var(--medal-silver-ink)" stroke-width="3" stroke-linecap="round" />
      {:else}
        <path d="m20 12 2.4 5 5.4.6-4 3.7 1.1 5.4L20 24l-4.9 2.7 1.1-5.4-4-3.7 5.4-.6z" fill="var(--medal-gold-ink)" />
      {/if}
    {:else}
      <path d={hex} fill="none" stroke="currentColor" stroke-width="1.6" stroke-dasharray="3 3" opacity="0.6" />
    {/if}
  </svg>
  {#if label}<span class="font-semibold">{name}</span>{/if}
</span>

<style>
  .shine svg { position: relative; }
  .shine { position: relative; overflow: hidden; }
  .shine::after {
    content: ''; position: absolute; inset: 0; pointer-events: none;
    background: linear-gradient(110deg, transparent 30%, rgb(255 255 255 / 0.6) 45%, transparent 60%);
    transform: translateX(-120%); animation: sweep 600ms 200ms ease-out 1 forwards;
  }
  @keyframes sweep { to { transform: translateX(120%); } }
  @media (prefers-reduced-motion: reduce) { .shine::after { display: none; } }
</style>
