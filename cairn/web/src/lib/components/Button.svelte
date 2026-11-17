<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Variant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'danger-solid';
  interface Props extends Omit<HTMLButtonAttributes, 'disabled'> {
    variant?: Variant;
    size?: 'sm' | 'md' | 'lg';
    loading?: boolean;
    disabled?: boolean;
    kbd?: string;
    /** Toggle buttons: sets aria-pressed and the pressed look. */
    pressed?: boolean;
    children: Snippet;
    el?: HTMLButtonElement | null;
  }
  let {
    variant = 'secondary',
    size = 'md',
    loading = false,
    disabled = false,
    kbd,
    pressed,
    children,
    onclick,
    type = 'button',
    class: cls = '',
    el = $bindable(null),
    ...rest
  }: Props = $props();

  const variants: Record<Variant, string> = {
    primary: 'bg-accent text-on-accent border-accent hover:bg-accent-hover hover:border-accent-hover',
    secondary: 'bg-surface text-text border-border-strong hover:border-accent',
    ghost: 'bg-transparent text-text border-transparent hover:bg-bg-sunk',
    danger: 'bg-danger-soft text-danger border-transparent hover:border-danger',
    'danger-solid': 'bg-danger text-surface border-danger',
  };
  const sizes = { sm: 'h-8 px-3 text-sm', md: 'h-9 px-4 text-sm', lg: 'h-14 px-10 text-xl font-display font-extrabold rounded-lg' };
  const inert = $derived(disabled || loading);

  function handle(e: MouseEvent & { currentTarget: EventTarget & HTMLButtonElement }) {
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
  class="inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-md border font-semibold transition-colors duration-200 ease-(--ease-calm) {pressed ? 'bg-accent-soft text-text border-accent' : variants[variant]} {sizes[size]} {inert ? 'cursor-not-allowed opacity-45' : 'cursor-pointer'} {cls}"
  aria-disabled={inert ? 'true' : undefined}
  aria-busy={loading ? 'true' : undefined}
  aria-pressed={pressed === undefined ? undefined : pressed}
  aria-keyshortcuts={kbd && kbd.length === 1 ? kbd.toLowerCase() : undefined}
  onclick={handle}
  {...rest}
>
  {#if loading}<span class="spinner" aria-hidden="true"></span>{/if}
  {@render children()}
  {#if kbd}<kbd class="kbd" aria-hidden="true">{kbd}</kbd>{/if}
</button>
