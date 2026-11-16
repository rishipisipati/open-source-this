<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  let {
    id,
    label,
    help,
    error,
    class: cls = '',
    children,
  }: { id: string; label: string; help?: string; error?: string | null; class?: string; children: Snippet<[{ describedby: string | undefined; invalid: boolean }]> } = $props();
  const describedby = $derived([help ? `${id}-help` : '', error ? `${id}-err` : ''].filter(Boolean).join(' ') || undefined);
</script>

<div class={cls}>
  <label class="label" for={id}>{label}</label>
  {@render children({ describedby, invalid: !!error })}
  {#if help}<p id="{id}-help" class="mt-1 text-xs text-muted">{help}</p>{/if}
  {#if error}<p id="{id}-err" class="mt-1 flex items-center gap-1 text-xs text-danger"><Icon name="alert" size={12} />{error}</p>{/if}
</div>
