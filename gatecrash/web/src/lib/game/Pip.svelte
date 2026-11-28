<script lang="ts">
  // One health pip: hexagon shield. full = green + check, low = amber (pulses), broken = dashed + crack.
  let { state, size = 26, pulse = false }: { state: 'full' | 'low' | 'broken' | 'empty'; size?: number; pulse?: boolean } = $props();
  const h = $derived(Math.round((size * 32) / 26));
</script>

<svg width={size} height={h} viewBox="0 0 26 32" aria-hidden="true" class="pip pip-{state}" class:pulse>
  <path d="M13 1.5 24.5 7v12.5c0 6-5.2 10.2-11.5 11.5C6.7 29.7 1.5 25.5 1.5 19.5V7Z" />
  {#if state === 'full' || state === 'low'}
    <path d="m7.5 16.5 4 4 7.5-8" class="mark" />
  {:else if state === 'broken'}
    <path d="M14 4.5 11 12l4 4-3.5 6 2 5" class="crack" />
  {/if}
</svg>

<style>
  .pip path:first-child { stroke-width: 1.5; transition: fill 150ms, stroke 150ms; }
  .pip-full path:first-child { fill: var(--pip-full); stroke: color-mix(in srgb, var(--pip-full) 70%, black); }
  .pip-low path:first-child { fill: var(--pip-low); stroke: color-mix(in srgb, var(--pip-low) 70%, black); }
  .pip-broken path:first-child, .pip-empty path:first-child { fill: transparent; stroke: var(--pip-broken); stroke-dasharray: 3 2.5; }
  .mark { fill: none; stroke: var(--scene-face); stroke-width: 2.6; stroke-linecap: round; stroke-linejoin: round; }
  .pip-low .mark { stroke: var(--scene-sign-ink); }
  .crack { fill: none; stroke: var(--pip-broken); stroke-width: 1.4; stroke-linejoin: round; }
  .pulse { animation: pip-pulse 1s ease-in-out infinite; }
  @keyframes pip-pulse { 50% { transform: scale(1.1); } }
  @media (prefers-reduced-motion: reduce) { .pulse { animation: none; } }
</style>
