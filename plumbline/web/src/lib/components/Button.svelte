<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  import Kbd from './Kbd.svelte';
  import Spinner from './Spinner.svelte';

  interface Props extends HTMLButtonAttributes {
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
    size?: 'sm' | 'md' | 'lg';
    icon?: string;
    loading?: boolean;
    kbd?: string;
    children?: Snippet;
    el?: HTMLButtonElement | null;
  }
  let {
    variant = 'secondary',
    size = 'md',
    icon,
    loading = false,
    kbd,
    children,
    class: cls = '',
    type = 'button',
    disabled,
    el = $bindable(null),
    onclick,
    ...rest
  }: Props = $props();

  const variants = {
    primary: 'bg-accent text-on-accent border-transparent hover:bg-accent-hover',
    secondary: 'bg-surface text-fg border-border hover:border-border-strong hover:bg-surface-2',
    ghost: 'bg-transparent text-fg-muted border-transparent hover:bg-surface-2 hover:text-fg',
    danger: 'bg-danger text-on-accent border-transparent hover:opacity-90',
  };
  const sizes = { sm: 'h-7 px-2 gap-1.5', md: 'h-8 px-3 gap-2', lg: 'h-10 px-4 gap-2 text-base' };
</script>

<button
  bind:this={el}
  {type}
  class="inline-flex shrink-0 items-center justify-center rounded-md border text-sm font-semibold whitespace-nowrap transition-colors duration-[var(--duration-fast)] select-none disabled:cursor-not-allowed disabled:opacity-50 {variants[
    variant
  ]} {sizes[size]} {cls}"
  disabled={disabled || loading}
  aria-busy={loading || undefined}
  onclick={(e) => {
    if (loading) return;
    onclick?.(e);
  }}
  {...rest}
>
  {#if loading}<Spinner />{:else if icon}<Icon name={icon} />{/if}
  {#if children}<span class="truncate">{@render children()}</span>{/if}
  {#if kbd && variant !== 'primary'}<Kbd>{kbd}</Kbd>{/if}
</button>
