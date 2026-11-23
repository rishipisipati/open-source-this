<script lang="ts">
  let { size = 14 }: { size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true" class="shrink-0">
  <rect x="1.25" y="2.25" width="13.5" height="11.5" rx="2.75" fill="none" stroke="var(--c-text)" stroke-width="1.5" />
  <path d="M1.25 6.5h13.5" stroke="var(--c-accent)" stroke-width="1.5" />
  <rect x="6.5" y="8.5" width="3" height="1.5" rx="0.75" fill="var(--c-text)" />
</svg>
