<script lang="ts">
  import type { CriterionStatus } from '../api/types';
  import { CRITERION } from '../labels';
  import Glyph from './Glyph.svelte';
  // Criterion status pill: glyph + text, override variant in the override color.
  let { status, overridden = false }: { status: CriterionStatus; overridden?: boolean } = $props();
  const s = $derived(CRITERION[status]);
</script>

<span class="u-pill u-pill-{overridden ? 'override' : s.tone}">
  <Glyph name={overridden ? 'pencil' : s.glyph} />{s.label}{overridden ? ' (override)' : ''}
</span>
