<script lang="ts">
  import type { Snippet } from 'svelte';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';

  interface Props {
    id: string;
    label: string;
    required?: boolean;
    hint?: string | null;
    error?: string | null;
    warning?: string | null;
    ghost?: string | null;
    labelHidden?: boolean;
    class?: string;
    children: Snippet<[{ describedBy: string | undefined; invalid: boolean }]>;
    labelExtra?: Snippet;
  }
  let { id, label, required = false, hint = null, error = null, warning = null, ghost = null, labelHidden = false, class: klass = '', children, labelExtra }: Props = $props();
  const describedBy = $derived(
    [ghost ? `${id}-ghost` : '', hint ? `${id}-hint` : '', error ? `${id}-error` : '', warning ? `${id}-warn` : ''].filter(Boolean).join(' ') || undefined,
  );
</script>

<div class={klass} id="{id}-field">
  <div class="flex items-baseline justify-between gap-2">
    <label for={id} class="field-label {labelHidden ? 'vh' : ''}">
      {label}{#if required}<span class="req">&nbsp;(required)</span>{/if}
    </label>
    {@render labelExtra?.()}
  </div>
  {@render children({ describedBy, invalid: !!error })}
  {#if ghost}<p id="{id}-ghost" class="num mt-1 text-xs text-text-muted" aria-live="polite">{ghost}</p>{/if}
  {#if error}
    <p id="{id}-error" class="field-error"><TriangleAlert size={14} strokeWidth={1.6} class="mt-px shrink-0" aria-hidden="true" /><span>{error}</span></p>
  {:else if warning}
    <p id="{id}-warn" class="field-warn"><TriangleAlert size={14} strokeWidth={1.6} class="mt-px shrink-0" aria-hidden="true" /><span>{warning}</span></p>
  {/if}
  {#if hint}<p id="{id}-hint" class="field-hint">{hint}</p>{/if}
</div>
