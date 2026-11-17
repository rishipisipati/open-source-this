<script lang="ts">
  let { size = 24, class: cls = '' }: { size?: number; class?: string } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 32 32" class="fill-accent {cls}" aria-hidden="true">
  <rect x="5" y="21" width="22" height="8" rx="4" />
  <rect x="8" y="12.5" width="16" height="7" rx="3.5" />
  <rect x="11.5" y="4.5" width="9" height="6.5" rx="3.25" />
</svg>
