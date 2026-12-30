<script lang="ts" module>
  export type GlyphName = 'check' | 'cross' | 'dashed' | 'pencil' | 'alert' | 'info' | 'plus' | 'trash' | 'chevron' | 'up' | 'down';
</script>

<script lang="ts">
  // 12px status glyphs from the design spec (always aria-hidden; text carries the meaning).
  let { name, size = 12 }: { name: GlyphName; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 12 12"
  fill="none"
  stroke="currentColor"
  stroke-width="1.6"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  class="shrink-0"
>
  {#if name === 'check'}<path d="M2.5 6.5l2.5 2.5 4.5-5.5" />
  {:else if name === 'cross'}<path d="M3 3l6 6M9 3l-6 6" />
  {:else if name === 'dashed'}<circle cx="6" cy="6" r="4.2" stroke-dasharray="2.2 2.2" />
  {:else if name === 'pencil'}<path d="M2.5 9.5l.5-2 5-5 1.5 1.5-5 5z" />
  {:else if name === 'alert'}<circle cx="6" cy="6" r="4.6" /><path d="M6 3.6v2.8M6 8.3v.1" />
  {:else if name === 'info'}<circle cx="6" cy="6" r="4.6" /><path d="M6 5.4v3M6 3.6v.1" />
  {:else if name === 'plus'}<path d="M6 2.5v7M2.5 6h7" />
  {:else if name === 'trash'}<path d="M2.5 3.5h7M4.5 3.5V2.5h3v1M3.5 3.5l.5 6h4l.5-6" />
  {:else if name === 'chevron'}<path d="M4.5 2.5L8 6l-3.5 3.5" />
  {:else if name === 'up'}<path d="M3 7.5L6 4.5l3 3" />
  {:else if name === 'down'}<path d="M3 4.5L6 7.5l3-3" />
  {/if}
</svg>
