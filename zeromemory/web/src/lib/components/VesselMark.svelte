<script lang="ts">
  // The brand mark: a thin ring, an ember disc and a dark slit (the Vessel at rest). Static.
  let { size = 24, dim = false }: { size?: number; dim?: boolean } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" class="shrink-0" style={dim ? 'opacity:.55;filter:saturate(.45)' : undefined}>
  <circle cx="12" cy="12" r="10.5" fill="none" stroke="var(--u-aura-ring)" stroke-width="1" />
  <circle cx="12" cy="12" r="6.5" fill="var(--u-accent)" />
  <ellipse cx="12" cy="12.6" rx="3.2" ry="1.1" fill="var(--u-aura-void)" />
</svg>
