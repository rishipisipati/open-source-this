<script lang="ts">
  import { runs } from '../coding';
  // Renders text with server-provided highlight offsets as <mark>. Never re-computes matches.
  let { text, highlights, from = 0, to }: { text: string; highlights: { start: number; end: number }[]; from?: number; to?: number } = $props();
</script>

{#each runs(text, highlights, from, to ?? text.length) as r, i (i)}{#if r.m}<mark class="w-hl">{r.t}</mark>{:else}{r.t}{/if}{/each}
