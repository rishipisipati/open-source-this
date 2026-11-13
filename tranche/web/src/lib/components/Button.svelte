<script lang="ts">
  import type { Component, Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Spinner from './Spinner.svelte';

  type Variant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'link';
  type Size = 'sm' | 'md' | 'lg';

  interface Props extends Omit<HTMLButtonAttributes, 'children'> {
    variant?: Variant;
    size?: Size;
    icon?: Component<{ size?: number; strokeWidth?: number; 'aria-hidden'?: boolean | 'true' }>;
    loading?: boolean;
    loadingLabel?: string;
    /** Visible-but-inert: keeps focus, explains why via tooltip + aria-description. */
    disabledReason?: string | null;
    kbd?: string;
    href?: string;
    children?: Snippet;
    class?: string;
  }

  let {
    variant = 'secondary',
    size = 'md',
    icon: Icon,
    loading = false,
    loadingLabel,
    disabledReason = null,
    kbd,
    href,
    children,
    class: klass = '',
    type = 'button',
    onclick,
    ...rest
  }: Props = $props();

  const sizes: Record<Size, string> = {
    sm: 'h-7 px-2.5 text-xs gap-1.5',
    md: 'h-8 px-3 text-sm gap-[7px]',
    lg: 'h-10 px-4 text-base gap-[7px]',
  };
  const variants: Record<Variant, string> = {
    primary: 'bg-accent text-accent-contrast shadow-sm hover:bg-accent-hover active:translate-y-[0.5px] active:shadow-none border border-transparent',
    secondary: 'bg-surface-raised text-text border border-border-strong shadow-sm hover:bg-surface-hover active:bg-surface-sunken',
    ghost: 'bg-transparent text-text-muted border border-transparent hover:bg-surface-hover hover:text-text active:bg-surface-sunken',
    danger: 'btn-danger border border-transparent shadow-sm',
    link: 'text-accent underline-offset-3 hover:underline px-0 h-auto border-0',
  };
  const iconSize = $derived(size === 'sm' ? 14 : 16);
  const inert = $derived(loading || !!disabledReason || !!rest.disabled);
  const cls = $derived(
    `inline-flex items-center justify-center whitespace-nowrap rounded-sm font-semibold transition-colors duration-[var(--duration-instant)] select-none ${variant === 'link' ? '' : sizes[size]} ${variants[variant]} ${inert ? 'opacity-45 cursor-not-allowed' : ''} ${loading ? '!opacity-80 cursor-progress' : ''} ${klass}`,
  );

  function handle(e: MouseEvent & { currentTarget: EventTarget & HTMLButtonElement }) {
    if (inert) {
      e.preventDefault();
      return;
    }
    onclick?.(e);
  }
</script>

{#if href && !inert}
  <a {href} class={cls} aria-keyshortcuts={rest['aria-keyshortcuts']}>
    {#if Icon}<Icon size={iconSize} strokeWidth={1.6} aria-hidden="true" />{/if}
    {@render children?.()}
    {#if kbd}<kbd class="num text-2xs font-medium {variant === 'primary' ? 'opacity-90' : 'opacity-70'}">{kbd}</kbd>{/if}
  </a>
{:else}
  <button
    {...rest}
    {type}
    class={cls}
    disabled={undefined}
    aria-disabled={inert ? 'true' : undefined}
    aria-busy={loading ? 'true' : undefined}
    title={disabledReason ?? rest.title}
    onclick={handle}
  >
    {#if loading}
      <Spinner size={iconSize - 2} />
    {:else if Icon}
      <Icon size={iconSize} strokeWidth={1.6} aria-hidden="true" />
    {/if}
    {#if loading && loadingLabel}{loadingLabel}{:else}{@render children?.()}{/if}{#if disabledReason}<span class="vh">. {disabledReason}</span>{/if}
    {#if kbd}<kbd class="num text-2xs font-medium {variant === 'primary' ? 'opacity-90' : 'opacity-70'}">{kbd}</kbd>{/if}
  </button>
{/if}
