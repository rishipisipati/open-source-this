<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';

  type Tone = 'neutral' | 'info' | 'success' | 'warning' | 'danger' | 'accent' | 'muted' | 'estimated';
  interface Props {
    tone?: Tone;
    icon?: string | null;
    children: Snippet;
    label?: string;
    onclick?: (e: MouseEvent) => void;
    class?: string;
    title?: string;
  }
  let { tone = 'neutral', icon = null, children, label, onclick, class: cls = '', title }: Props = $props();
  const tones: Record<Tone, string> = {
    neutral: 'bg-surface-2 text-fg-muted border-border',
    muted: 'bg-transparent text-fg-subtle border-border',
    info: 'bg-info-soft text-info-fg border-transparent',
    success: 'bg-success-soft text-success-fg border-transparent',
    warning: 'bg-warning-soft text-warning-fg border-transparent',
    danger: 'bg-danger-soft text-danger-fg border-transparent',
    accent: 'bg-accent-soft text-accent-fg border-transparent',
    estimated: 'bg-transparent text-warning-fg border-dashed border-warning',
  };
  const base = $derived(`inline-flex h-5 shrink-0 items-center gap-1 rounded-pill border px-2 text-2xs font-semibold whitespace-nowrap ${tones[tone]} ${cls}`);
</script>

{#if onclick}
  <button type="button" class="{base} hover:brightness-95 focus-visible:outline-2" aria-label={label} {title} {onclick}>
    {#if icon}<Icon name={icon} size={12} />{/if}{@render children()}
  </button>
{:else}
  <span class={base} aria-label={label} {title}>
    {#if icon}<Icon name={icon} size={12} />{/if}{@render children()}
  </span>
{/if}
