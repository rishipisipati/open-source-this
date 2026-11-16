<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon, { type IconName } from './Icon.svelte';

  type Props = HTMLButtonAttributes & {
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger' | 'danger-ghost';
    size?: 'sm' | 'md' | 'lg';
    icon?: IconName;
    loading?: boolean;
    kbd?: string;
    full?: boolean;
    el?: HTMLButtonElement | null;
    children?: Snippet;
  };
  let {
    variant = 'secondary',
    size = 'md',
    icon,
    loading = false,
    kbd,
    full = false,
    disabled = false,
    type = 'button',
    el = $bindable(null),
    class: cls = '',
    children,
    onclick,
    ...rest
  }: Props = $props();

  const inactive = $derived(Boolean(disabled) || loading);
</script>

<button
  bind:this={el}
  {type}
  class="btn btn-{variant} btn-{size} {full ? 'w-full' : ''} {cls}"
  class:icon-only={!children}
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
    <span class="spinner" aria-hidden="true"></span>
  {:else if icon}
    <Icon name={icon} size={size === 'sm' ? 14 : 16} />
  {/if}
  {#if children}<span class="truncate">{@render children()}</span>{/if}
  {#if kbd}<kbd>{kbd}</kbd>{/if}
</button>

<style>
  .btn {
    display: inline-flex; align-items: center; justify-content: center; gap: 6px;
    height: var(--spacing-control); padding: 0 12px; border-radius: var(--radius-sm);
    font-size: var(--text-sm); font-weight: 500; line-height: 1; white-space: nowrap;
    border: 1px solid transparent; transition: background var(--duration-fast), border-color var(--duration-fast);
    flex-shrink: 0;
  }
  .btn-sm { height: var(--spacing-control-sm); padding: 0 8px; font-size: var(--text-xs); gap: 4px; }
  .btn-lg { height: var(--spacing-control-lg); padding: 0 16px; font-size: var(--text-base); }
  .icon-only { padding: 0; width: var(--spacing-control); }
  .btn-sm.icon-only { width: var(--spacing-control-sm); }
  .btn-primary { background: var(--accent); color: var(--fg-on-accent); }
  .btn-primary:hover { background: var(--accent-hover); }
  .btn-secondary { background: var(--surface); border-color: var(--line-strong); color: var(--fg); }
  .btn-secondary:hover { background: var(--surface-2); }
  .btn-ghost { background: transparent; color: var(--fg-muted); }
  .btn-ghost:hover { background: var(--surface-2); color: var(--fg); }
  .btn-danger { background: var(--crit); color: var(--fg-on-accent); }
  .btn-danger:hover { filter: brightness(1.08); }
  .btn-danger-ghost { background: transparent; color: var(--crit-fg); }
  .btn-danger-ghost:hover { background: var(--crit-soft); }
  .btn[aria-disabled='true'] { opacity: 0.45; }
  .btn[aria-busy='true'] { opacity: 1; cursor: progress; }
  .btn kbd { margin-left: 2px; }
  .btn-primary kbd { background: transparent; box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--fg-on-accent) 45%, transparent); color: var(--fg-on-accent); }
  .spinner {
    width: 14px; height: 14px; border-radius: 50%; border: 2px solid currentColor; border-right-color: transparent;
    animation: spin 0.7s linear infinite;
  }
</style>
