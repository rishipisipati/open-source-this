<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Kbd from './Kbd.svelte';
  import Spinner from './Spinner.svelte';

  type Variant = 'primary' | 'secondary' | 'ghost' | 'danger';
  interface Props extends Omit<HTMLButtonAttributes, 'disabled'> {
    variant?: Variant;
    size?: 'sm' | 'md';
    loading?: boolean;
    disabled?: boolean;
    kbd?: string | string[];
    el?: HTMLButtonElement | null;
    children: Snippet;
  }
  let {
    variant = 'secondary',
    size = 'md',
    loading = false,
    disabled = false,
    kbd,
    el = $bindable(null),
    children,
    onclick,
    type = 'button',
    class: cls = '',
    ...rest
  }: Props = $props();

  const styles: Record<Variant, string> = {
    primary: 'bg-accent text-fg-on-accent border-accent hover:bg-accent-hover hover:border-accent-hover',
    secondary: 'bg-surface text-fg border-border-strong hover:bg-surface-sunken',
    ghost: 'bg-transparent text-fg-muted border-transparent hover:bg-surface-sunken hover:text-fg',
    danger: 'bg-danger text-fg-on-accent border-danger hover:opacity-90',
  };
  const inert = $derived(disabled || loading);

  function click(e: MouseEvent & { currentTarget: EventTarget & HTMLButtonElement }) {
    if (inert) {
      e.preventDefault();
      return;
    }
    onclick?.(e);
  }
</script>

<button
  bind:this={el}
  {type}
  {...rest}
  class="relative inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-md border font-[550] transition-colors duration-(--duration-fast)
    {size === 'sm' ? 'h-7 px-2.5 text-xs' : 'h-[30px] px-3 text-sm'} {styles[variant]}
    {inert ? 'cursor-not-allowed opacity-45' : ''} {cls}"
  aria-disabled={inert ? 'true' : undefined}
  aria-busy={loading ? 'true' : undefined}
  onclick={click}
>
  <span class="inline-flex items-center gap-2 {loading ? 'invisible' : ''}">
    {@render children()}
    {#if kbd}<span class={variant === 'primary' ? 'kbd-on-accent' : ''}><Kbd keys={kbd} /></span>{/if}
  </span>
  {#if loading}<span class="absolute inset-0 flex items-center justify-center"><Spinner /></span>{/if}
</button>
