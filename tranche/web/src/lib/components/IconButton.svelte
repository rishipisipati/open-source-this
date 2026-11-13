<script lang="ts">
  import type { Component } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  interface Props extends HTMLButtonAttributes {
    label: string;
    icon: Component<{ size?: number; strokeWidth?: number }>;
    size?: 'sm' | 'md' | 'lg';
    tooltip?: boolean;
    pressed?: boolean;
  }
  let { label, icon: Icon, size = 'md', tooltip = true, pressed, class: klass = '', ...rest }: Props = $props();
  const dim = $derived(size === 'sm' ? 'size-7' : size === 'lg' ? 'size-10' : 'size-8');
</script>

<span class="group relative inline-flex">
  <button
    type="button"
    aria-label={label}
    aria-pressed={pressed}
    class="grid {dim} place-items-center rounded-sm border border-transparent text-text-muted transition-colors duration-[var(--duration-instant)] hover:bg-surface-hover hover:text-text active:bg-surface-sunken {klass}"
    {...rest}
  >
    <Icon size={size === 'sm' ? 14 : 16} strokeWidth={1.6} />
  </button>
  {#if tooltip}
    <span
      role="presentation"
      aria-hidden="true"
      class="pointer-events-none absolute top-full left-1/2 z-50 mt-1.5 -translate-x-1/2 rounded-sm bg-text px-2 py-1 text-xs font-medium whitespace-nowrap text-bg opacity-0 shadow-md transition-opacity delay-0 duration-[var(--duration-fast)] group-hover:opacity-100 group-hover:delay-500"
      >{label}</span
    >
  {/if}
</span>
