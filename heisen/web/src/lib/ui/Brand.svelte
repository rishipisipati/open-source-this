<script lang="ts">
  let { size = 22, word = true }: { size?: number; word?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-[9px] text-[15px] font-semibold tracking-[-0.01em]">
  <svg width={size} height={size} viewBox="0 0 22 22" aria-hidden="true">
    <rect width="22" height="22" rx="5" fill="var(--h-text)" />
    <g fill="var(--h-bg)">
      <rect x="4" y="4" width="4" height="4" rx="1" />
      <rect x="9" y="4" width="4" height="4" rx="1" opacity=".4" />
      <rect x="14" y="4" width="4" height="4" rx="1" opacity=".4" />
      <rect x="4" y="9" width="4" height="4" rx="1" opacity=".4" />
      <rect x="14" y="9" width="4" height="4" rx="1" opacity=".4" />
      <rect x="4" y="14" width="4" height="4" rx="1" opacity=".4" />
      <rect x="9" y="14" width="4" height="4" rx="1" opacity=".4" />
      <rect x="14" y="14" width="4" height="4" rx="1" opacity=".4" />
    </g>
    <path d="M9 9h4v4z" fill="var(--h-fail)" />
    <path d="M9 9v4h4z" fill="var(--h-pass)" />
  </svg>
  {#if word}<span>Heisen</span>{/if}
</span>
