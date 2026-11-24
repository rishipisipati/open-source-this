<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Spinner from './Spinner.svelte';

  type Props = HTMLButtonAttributes & {
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
    size?: 'sm' | 'md';
    loading?: boolean;
    icon?: boolean;
    children?: Snippet;
    el?: HTMLButtonElement | null;
  };
  let {
    variant = 'secondary',
    size = 'md',
    loading = false,
    icon = false,
    disabled = false,
    type = 'button',
    class: cls = '',
    children,
    onclick,
    el = $bindable(null),
    ...rest
  }: Props = $props();

  const inactive = $derived(Boolean(disabled) || loading);
</script>

<button
  bind:this={el}
  {type}
  class="u-btn u-btn-{variant} {size === 'sm' ? 'h-7' : 'h-8'} {icon ? (size === 'sm' ? 'w-7' : 'w-8') + ' px-0' : 'px-3'} {cls}"
  aria-disabled={inactive ? 'true' : undefined}
  aria-busy={loading ? 'true' : undefined}
  onclick={(e) => {
    if (inactive) {
      e.preventDefault();
      return;
    }
    onclick?.(e);
  }}
  {...rest}
>
  {#if loading}
    <span class="invisible flex items-center gap-1.5">{@render children?.()}</span>
    <span class="absolute inset-0 grid place-items-center"><Spinner /></span>
  {:else}
    {@render children?.()}
  {/if}
</button>
