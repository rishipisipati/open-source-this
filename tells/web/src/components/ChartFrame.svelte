<script lang="ts">
  // Heading, chart, one source line ("n = … dates … What's in here"), then a table.
  import type { Snippet } from 'svelte';
  import type { Stat } from '../lib/protocol';
  import { num, range } from '../lib/format';
  import { ui } from '../lib/ui.svelte';
  let {
    title,
    stat = null,
    level = 2,
    children,
  }: { title: string; stat?: Stat | null; level?: 2 | 3; children: Snippet } = $props();
</script>

<section class="mt-10 first:mt-0">
  {#if level === 2}<h2 class="serif mb-4 text-xl">{title}</h2>{:else}<h3 class="mb-3 font-semibold">{title}</h3>{/if}
  {@render children()}
  {#if stat}
    <p class="mt-3 text-xs text-muted">
      n&nbsp;=&nbsp;{num(stat.n)}. {range(stat.range)}{stat.overlap ? `, compared over ${range(stat.overlap)}` : ''}.
      <button type="button" class="link" onclick={() => ui.go('coverage')}>What's in here</button>
    </p>
  {/if}
</section>
