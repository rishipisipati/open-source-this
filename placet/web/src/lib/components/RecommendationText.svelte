<script lang="ts">
  import type { Recommendation } from '../api/types';
  import { RECOMMENDATION } from '../labels';
  import Glyph from './Glyph.svelte';
  let { value, size = 'sm' }: { value: Recommendation; size?: 'sm' | 'lg' } = $props();
  const r = $derived(RECOMMENDATION[value]);
</script>

<span class="u-tone-{r.tone} inline-flex items-center gap-1.5 whitespace-nowrap {size === 'lg' ? 'text-base font-semibold' : 'font-medium'}">
  <Glyph name={r.glyph} size={size === 'lg' ? 14 : 12} />{r.label}
</span>
