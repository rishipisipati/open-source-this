<script lang="ts" module>
  export type Tone = 'neutral' | 'accent' | 'ok' | 'warn' | 'danger';
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  let { tone = 'neutral', children }: { tone?: Tone; children: Snippet } = $props();
</script>

<!-- Color is never the only signal: always pass a text label. -->
<span class="u-badge u-badge-{tone}">{@render children()}</span>
