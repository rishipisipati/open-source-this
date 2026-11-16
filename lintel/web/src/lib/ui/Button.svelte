<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  type Variant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'danger-solid';
  let {
    variant = 'secondary',
    size = 'md',
    loading = false,
    disabled = false,
    disabledReason,
    children,
    class: cls = '',
    el = $bindable(),
    ...rest
  }: Omit<HTMLButtonAttributes, 'class'> & {
    class?: string;
    variant?: Variant;
    size?: 'sm' | 'md';
    loading?: boolean;
    disabledReason?: string;
    children?: Snippet;
    el?: HTMLButtonElement;
  } = $props();

  const V: Record<Variant, string> = {
    primary: 'bg-accent text-on-accent hover:bg-accent-hover border border-transparent',
    secondary: 'bg-raised text-fg border border-border-strong hover:bg-sunken',
    ghost: 'bg-transparent text-fg border border-transparent hover:bg-sunken',
    danger: 'bg-danger-bg text-danger border border-danger hover:brightness-95',
    'danger-solid': 'bg-danger text-bg border border-danger hover:brightness-110',
  };
  // Disabled with a reason stays focusable (aria-disabled) so the tooltip is reachable.
  const soft = $derived(disabled && !!disabledReason);
</script>

<button
  bind:this={el}
  {...rest}
  disabled={(disabled && !soft) || undefined}
  aria-disabled={disabled || loading ? 'true' : undefined}
  aria-busy={loading ? 'true' : undefined}
  title={soft ? disabledReason : rest.title}
  onclick={(e) => {
    if (disabled || loading) {
      e.preventDefault();
      return;
    }
    rest.onclick?.(e);
  }}
  class="relative inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-sm font-medium transition-colors
    {size === 'sm' ? 'h-7 px-2 text-xs' : 'h-8 px-3 text-sm'} {V[variant]}
    {disabled ? 'opacity-50' : ''} {cls}"
>
  <span class="inline-flex items-center gap-1.5 {loading ? 'invisible' : ''}">{@render children?.()}</span>
  {#if loading}<span class="absolute inset-0 flex items-center justify-center"><Icon name="spinner" size={14} /></span>{/if}
</button>
