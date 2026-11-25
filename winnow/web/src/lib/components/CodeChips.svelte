<script lang="ts">
  import CodeChip from './CodeChip.svelte';
  import { chips } from '../coding';
  import type { CodeSummary } from '../api/types';
  let { codes }: { codes: Pick<CodeSummary, 'responsive' | 'privileged' | 'hot'> } = $props();
</script>

<span class="inline-flex shrink-0 items-center gap-1">
  {#each chips(codes) as c (c.kind)}<CodeChip chip={c} />{/each}
</span>
