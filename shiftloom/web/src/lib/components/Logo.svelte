<script lang="ts">
  let { size = 28 }: { size?: number } = $props();
</script>

<svg viewBox="0 0 32 32" width={size} height={size} aria-hidden="true">
  <rect width="32" height="32" rx="8" fill="var(--ink)" />
  <g stroke-width="3.2" stroke-linecap="round">
    <path d="M8 9h11" stroke="var(--lead)" />
    <path d="M12 16h13" stroke="var(--bar)" />
    <path d="M7 23h10" stroke="var(--counter)" />
  </g>
  <g stroke="var(--paper)" stroke-width="1.3" opacity=".5"><path d="M10 5v22M16 5v22M22 5v22" /></g>
</svg>
