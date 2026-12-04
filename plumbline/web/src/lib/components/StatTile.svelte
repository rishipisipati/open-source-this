<script lang="ts">
  import type { Stat } from '../api/client';
  import { explain } from '../explain.svelte';
  import { statText } from '../format';
  import Icon from './Icon.svelte';
  import Skeleton from './Skeleton.svelte';
  import StatusChip from './StatusChip.svelte';

  interface Props {
    label: string;
    stat?: Stat | null;
    /** Display override, e.g. a raw number without a trace. */
    text?: string;
    sub?: string;
    loading?: boolean;
    size?: 'md' | 'lg';
    class?: string;
  }
  let { label, stat = null, text, sub, loading = false, size = 'lg', class: cls = '' }: Props = $props();
  const value = $derived(text ?? (stat ? statText(stat.trace.key, stat.value) : '—'));
  function open() {
    if (stat) explain.show(stat.trace, stat.estimated ?? false);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="group relative flex min-w-0 flex-col gap-1 rounded-md border border-border bg-surface px-3.5 py-3 focus-within:border-accent {cls}"
  data-stat-tile
  role="group"
  aria-label={label}
  onkeydown={(e) => {
    if (e.key === 'e' && stat && !e.metaKey && !e.ctrlKey) {
      e.preventDefault();
      open();
    }
  }}
>
  <div class="flex items-center gap-2">
    <span class="caps truncate">{label}</span>
    {#if stat?.estimated}<StatusChip tone="estimated">estimated</StatusChip>{/if}
    {#if stat}
      <button type="button" class="ml-auto inline-flex size-6 items-center justify-center rounded-full text-fg-subtle hover:bg-surface-2 hover:text-fg" aria-label="Explain {label}" onclick={open}>
        <Icon name="help" size={15} />
      </button>
    {/if}
  </div>
  {#if loading}
    <Skeleton w="60%" h={size === 'lg' ? 34 : 24} />
  {:else if stat}
    <button type="button" class="num w-fit rounded-xs text-left font-medium text-fg hover:text-accent-fg {size === 'lg' ? 'text-3xl' : 'text-2xl'}" onclick={open} aria-label="{label} {value}. Explain">
      {value}
    </button>
  {:else}
    <span class="num font-medium text-fg {size === 'lg' ? 'text-3xl' : 'text-2xl'}">{value}</span>
  {/if}
  {#if sub}<span class="text-xs text-fg-muted">{sub}</span>{/if}
</div>
