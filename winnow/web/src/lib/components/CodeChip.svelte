<script lang="ts">
  import type { Chip } from '../coding';
  // Coding chip: glyph + short label, colours per spec 1.1. Never colour alone.
  let { chip, long = false }: { chip: Chip; long?: boolean } = $props();
</script>

<span class="w-chip w-chip-{chip.kind}" title={chip.long}>
  <i class="w-glyph w-glyph-{chip.kind}" aria-hidden="true"></i><span class={long ? '' : 'sr-only'}>{chip.long}</span><span aria-hidden={!long} class={long ? 'sr-only' : ''}>{chip.short}</span>
</span>
