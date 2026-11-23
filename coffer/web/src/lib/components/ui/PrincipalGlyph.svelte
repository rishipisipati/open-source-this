<script lang="ts">
  import { initials, type PrincipalKindUI } from '../../format';

  let { kind, name, size = 20 }: { kind: PrincipalKindUI; name: string; size?: number } = $props();
</script>

{#if kind === 'group'}
  <svg width={size} height={size} viewBox="0 0 20 20" aria-hidden="true" class="shrink-0 text-info">
    <circle cx="7.5" cy="10" r="5" fill="var(--c-info-soft)" stroke="currentColor" stroke-width="1.25" />
    <circle cx="12.5" cy="10" r="5" fill="var(--c-info-soft)" fill-opacity="0.85" stroke="currentColor" stroke-width="1.25" />
  </svg>
{:else if kind === 'agent'}
  <svg width={size} height={size} viewBox="0 0 20 20" aria-hidden="true" class="shrink-0 text-accent">
    <rect x="1" y="1" width="18" height="18" rx="5" fill="var(--c-accent-soft)" />
    <path d="M10 5.2l4.2 2.4v4.8L10 14.8l-4.2-2.4V7.6z" fill="currentColor" />
  </svg>
{:else}
  <span
    class="inline-flex shrink-0 items-center justify-center rounded-pill bg-sunken font-mono text-muted
      {kind === 'guest' ? 'border border-dashed border-muted' : 'border border-line-strong'}"
    style="width:{size}px;height:{size}px;font-size:{Math.round(size * 0.4)}px"
    aria-hidden="true">{initials(name)}</span
  >
{/if}
