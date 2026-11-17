<script lang="ts">
  import type { Tier } from '../api/types';
  import { TIER_NUM } from '../format';
  let { tier, class: cls = '' }: { tier: Tier; class?: string } = $props();
</script>

<span class="tier-glyph leading-none {cls}" data-tier={TIER_NUM[tier]} aria-hidden="true"></span>
