<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  interface Props extends Omit<HTMLInputAttributes, 'value'> {
    label: string;
    value?: string | number | null;
    hint?: string;
    error?: string | null;
    unit?: string;
    numeric?: boolean;
    id: string;
    el?: HTMLInputElement | null;
  }
  let {
    label,
    value = $bindable(''),
    hint,
    error = null,
    unit,
    numeric = false,
    id,
    el = $bindable(null),
    class: cls = '',
    ...rest
  }: Props = $props();

  const describedBy = $derived([error ? `${id}-err` : null, hint ? `${id}-hint` : null].filter(Boolean).join(' ') || undefined);
</script>

<div class="flex flex-col gap-1.5 {cls}">
  <label for={id} class="text-sm text-muted">{label}</label>
  <div class="relative flex items-center">
    <input
      bind:this={el}
      bind:value
      {id}
      class="h-9 w-full rounded-md border bg-surface px-3 text-base text-fg placeholder:text-muted disabled:opacity-60
        {error ? 'border-bad' : 'border-line hover:border-line-strong'}
        {numeric ? 'num text-right' : ''} {unit ? 'pr-16' : ''}"
      aria-invalid={error ? 'true' : undefined}
      aria-describedby={describedBy}
      {...rest}
    />
    {#if unit}
      <span class="pointer-events-none absolute right-3 text-sm text-muted">{unit}</span>
    {/if}
  </div>
  {#if error}
    <p id="{id}-err" class="flex items-center gap-1.5 text-xs text-bad"><Icon name="alert" size={14} />{error}</p>
  {/if}
  {#if hint}
    <p id="{id}-hint" class="text-xs text-muted">{hint}</p>
  {/if}
</div>
