<script lang="ts">
  import type { Tier } from '../api/types';
  import { TIER_LABEL, TIER_NUM } from '../format';

  let { tier, size = 'md' }: { tier: Tier | null; size?: 'sm' | 'md' } = $props();
  const cls: Record<Tier, string> = {
    on_track: 'bg-tier-ontrack-bg text-tier-ontrack-fg',
    watch: 'bg-tier-watch-bg text-tier-watch-fg',
    support: 'bg-tier-support-bg text-tier-support-fg',
    intensive: 'bg-tier-intensive-bg text-tier-intensive-fg',
  };
</script>

<span
  class="inline-flex items-center gap-1.5 rounded-pill font-semibold whitespace-nowrap {size === 'sm' ? 'h-5 px-2 text-xs' : 'h-6 px-2.5 text-sm'} {tier
    ? cls[tier]
    : 'border border-border-strong bg-surface-2 text-muted'}"
>
  {#if tier}<span class="tier-glyph text-xs leading-none" data-tier={TIER_NUM[tier]} aria-hidden="true"></span>{TIER_LABEL[tier]}{:else}Not tested{/if}
</span>
