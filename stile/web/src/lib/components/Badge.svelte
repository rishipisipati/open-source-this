<script lang="ts" module>
  export type Tone = 'neutral' | 'info' | 'idle' | 'accent' | 'ok' | 'warn' | 'danger';
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  let { tone = 'neutral', dot = false, children }: { tone?: Tone; dot?: boolean; children: Snippet } = $props();
</script>

<!-- Color is never the only signal: always pass a text label. -->
<span class="u-badge u-badge-{tone}">{#if dot}<i aria-hidden="true"></i>{/if}{@render children()}</span>
