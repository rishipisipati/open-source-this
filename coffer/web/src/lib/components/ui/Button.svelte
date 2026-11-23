<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  import Spinner from './Spinner.svelte';
  import Kbd from './Kbd.svelte';

  type Props = Omit<HTMLButtonAttributes, 'disabled'> & {
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
    size?: 'md' | 'sm';
    icon?: string;
    /** Icon-only button: renders 32x32 and uses this as aria-label. */
    label?: string;
    loading?: boolean;
    disabled?: boolean;
    /** When set, the button is aria-disabled and this is its tooltip. */
    disabledReason?: string | null;
    kbd?: string;
    children?: Snippet;
    el?: HTMLButtonElement | null | undefined;
  };
  let {
    variant = 'secondary',
    size = 'md',
    icon,
    label,
    loading = false,
    disabled = false,
    disabledReason = null,
    kbd,
    children,
    el = $bindable(),
    type = 'button',
    class: klass = '',
    onclick,
    title,
    ...rest
  }: Props = $props();

  const off = $derived(disabled || !!disabledReason);
  const v = {
    primary: 'bg-accent text-on-accent border border-transparent',
    secondary: 'bg-raised text-ink border border-line-strong',
    ghost: 'bg-transparent text-ink border border-transparent',
    danger: 'bg-danger text-on-accent border border-transparent',
  };
  const hov = {
    primary: 'hover:bg-accent-hover',
    secondary: 'hover:bg-sunken',
    ghost: 'hover:bg-sunken',
    danger: 'hover:opacity-90',
  };
  const iconOnly = $derived(!children && !!label);
</script>

<button
  bind:this={el}
  {type}
  class="relative inline-flex shrink-0 items-center justify-center gap-1.5 rounded-md font-semibold whitespace-nowrap transition-colors duration-(--duration-fast) select-none
    {size === 'sm' ? 'h-7 text-xs' : 'h-control text-sm'}
    {iconOnly ? (size === 'sm' ? 'w-7' : 'w-8') : 'px-3'}
    {v[variant]} {off ? 'opacity-45' : hov[variant]} {klass}"
  aria-disabled={off ? 'true' : undefined}
  aria-busy={loading ? 'true' : undefined}
  aria-label={iconOnly ? label : rest['aria-label']}
  title={disabledReason ?? title ?? (iconOnly ? label : undefined)}
  onclick={(e) => {
    if (off || loading) {
      e.preventDefault();
      return;
    }
    onclick?.(e);
  }}
  {...rest}
>
  {#if loading}
    <Spinner />
  {:else if icon}
    <Icon name={icon} size={16} />
  {/if}
  {@render children?.()}
  {#if kbd}<Kbd keys={kbd} class="ml-1" />{/if}
</button>
