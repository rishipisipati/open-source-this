<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  import Spinner from './Spinner.svelte';

  type Variant = 'primary' | 'secondary' | 'ghost' | 'danger';
  interface Props extends Omit<HTMLButtonAttributes, 'disabled'> {
    variant?: Variant;
    size?: 'md' | 'sm';
    icon?: string;
    iconRight?: string;
    loading?: boolean;
    disabled?: boolean;
    href?: string;
    el?: HTMLElement | null;
    children?: Snippet;
    class?: string;
  }
  let {
    variant = 'secondary',
    size = 'md',
    icon,
    iconRight,
    loading = false,
    disabled = false,
    href,
    el = $bindable(null),
    children,
    class: cls = '',
    onclick,
    type = 'button',
    ...rest
  }: Props = $props();

  const base =
    'inline-flex items-center justify-center gap-2 rounded-md font-medium whitespace-nowrap select-none transition-colors duration-100 active:translate-y-px aria-disabled:opacity-45 aria-disabled:active:translate-y-0';
  const sizes = { md: 'h-9 px-3.5 text-sm', sm: 'h-7 px-2.5 text-xs' };
  const variants: Record<Variant, string> = {
    primary: 'bg-accent text-on-accent hover:bg-accent-hover aria-disabled:hover:bg-accent',
    secondary: 'bg-surface-2 border border-line text-fg hover:bg-surface-3 aria-disabled:hover:bg-surface-2',
    ghost: 'text-fg hover:bg-surface-2 aria-disabled:hover:bg-transparent',
    danger: 'text-bad border border-bad hover:bg-bad hover:text-on-accent aria-disabled:hover:bg-transparent aria-disabled:hover:text-bad',
  };
  const inactive = $derived(disabled || loading);
  const classes = $derived(`${base} ${sizes[size]} ${variants[variant]} ${cls}`);

  function click(e: MouseEvent & { currentTarget: EventTarget & HTMLButtonElement }) {
    if (inactive) {
      e.preventDefault();
      return;
    }
    onclick?.(e);
  }
</script>

{#snippet inner()}
  {#if loading}
    <Spinner />
  {:else if icon}
    <Icon name={icon} size={size === 'sm' ? 14 : 16} />
  {/if}
  {@render children?.()}
  {#if iconRight}<Icon name={iconRight} size={size === 'sm' ? 14 : 16} />{/if}
{/snippet}

{#if href}
  <a bind:this={el} {href} class={classes} aria-disabled={inactive || undefined}>{@render inner()}</a>
{:else}
  <button
    bind:this={el}
    {type}
    class={classes}
    aria-disabled={inactive || undefined}
    aria-busy={loading || undefined}
    onclick={click}
    {...rest}
  >
    {@render inner()}
  </button>
{/if}
