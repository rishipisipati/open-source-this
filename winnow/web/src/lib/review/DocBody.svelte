<script lang="ts">
  import Marked from '../components/Marked.svelte';
  import { blocks } from '../coding';
  // Document body as a printed page: paragraphs, quoted blocks (collapsed after 6 lines), server highlights.
  let { text, highlights }: { text: string; highlights: { start: number; end: number }[] } = $props();
  const bs = $derived(blocks(text));
  let open = $state<Record<number, boolean>>({});
  $effect(() => {
    void text;
    open = {};
  });
  function cutAfter(start: number, n: number): number {
    let i = start;
    for (let k = 0; k < n; k++) {
      const j = text.indexOf('\n', i);
      if (j < 0) return text.length;
      i = j + 1;
    }
    return i - 1;
  }
</script>

<div class="w-read">
  {#each bs as b, i (b.start)}
    {#if b.kind === 'para'}
      <p><Marked {text} {highlights} from={b.start} to={b.end} /></p>
    {:else if b.lines > 6 && !open[i]}
      <blockquote class="w-quote"><Marked {text} {highlights} from={b.start} to={cutAfter(b.start, 6)} /></blockquote>
      <button type="button" class="-mt-2 mb-3 rounded-sm font-sans text-sm text-accent underline underline-offset-2" onclick={() => (open[i] = true)}>Show {b.lines - 6} quoted lines</button>
    {:else}
      <blockquote class="w-quote"><Marked {text} {highlights} from={b.start} to={b.end} /></blockquote>
    {/if}
  {/each}
  {#if bs.length === 0}<p class="text-ink-3">This document has no text.</p>{/if}
</div>
