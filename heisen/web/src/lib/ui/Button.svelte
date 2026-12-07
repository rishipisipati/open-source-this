<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Props = Omit<HTMLButtonAttributes, 'disabled'> & {
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
    size?: 'md' | 'sm';
    loading?: boolean;
    disabled?: boolean;
    children: Snippet;
    el?: HTMLButtonElement | null;
  };
  let {
    variant = 'secondary',
    size = 'md',
    loading = false,
    disabled = false,
    children,
    class: cls = '',
    type = 'button',
    onclick,
    el = $bindable(null),
    ...rest
  }: Props = $props();
  const inert = $derived(disabled || loading);
</script>

<button
  bind:this={el}
  {type}
  class="btn btn-{variant} {size === 'sm' ? 'btn-sm' : ''} {cls}"
  aria-disabled={inert ? 'true' : undefined}
  aria-busy={loading ? 'true' : undefined}
  onclick={(e) => {
    if (inert) {
      e.preventDefault();
      return;
    }
    onclick?.(e);
  }}
  {...rest}
>
  {#if loading}
    <span class="relative inline-flex items-center justify-center">
      <span class="invisible inline-flex items-center gap-1.5">{@render children()}</span>
      <span class="spinner absolute" aria-hidden="true"></span>
      <span class="sr-only">Working…</span>
    </span>
  {:else}
    {@render children()}
  {/if}
</button>

<style>
  .spinner {
    width: 14px;
    height: 14px;
    border-radius: 999px;
    border: 2px solid currentColor;
    border-right-color: transparent;
    animation: spin 0.7s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
