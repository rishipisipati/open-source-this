<script lang="ts">
  import type { Snippet } from 'svelte';
  import Button from './Button.svelte';
  import Icon, { type IconName } from './Icon.svelte';

  let {
    kind = 'empty',
    message,
    onretry,
    icon,
    children,
    compact = false
  }: {
    kind?: 'empty' | 'error';
    message: string;
    onretry?: () => void;
    icon?: IconName;
    children?: Snippet;
    compact?: boolean;
  } = $props();
</script>

<div class="state" class:compact class:error={kind === 'error'} role={kind === 'error' ? 'alert' : undefined}>
  {#if icon || kind === 'error'}<Icon name={icon ?? 'alert'} size={compact ? 16 : 20} class="ic" />{/if}
  <p>{message}</p>
  {#if children}<div class="extra">{@render children()}</div>{/if}
  {#if onretry}<Button size="sm" icon="refresh" onclick={onretry}>Retry</Button>{/if}
</div>

<style>
  .state { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; text-align: center; padding: 48px 24px; color: var(--fg-muted); }
  .state.compact { padding: 20px 16px; gap: 8px; align-items: flex-start; text-align: left; flex-direction: row; flex-wrap: wrap; }
  .state.error :global(.ic) { color: var(--crit); }
  .state :global(.ic) { color: var(--fg-subtle-text); }
  p { margin: 0; max-width: 52ch; }
  .compact p { flex: 1; min-width: 200px; }
  .extra { display: flex; gap: 8px; flex-wrap: wrap; justify-content: center; }
</style>
