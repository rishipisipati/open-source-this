<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLInputAttributes, 'value'> {
    label: string;
    value?: string | number | null;
    help?: string;
    error?: string | null;
    id?: string;
    hideLabel?: boolean;
    el?: HTMLInputElement | null;
  }
  let {
    label,
    value = $bindable(),
    help,
    error = null,
    id = `in-${Math.random().toString(36).slice(2, 9)}`,
    hideLabel = false,
    class: cls = '',
    el = $bindable(null),
    ...rest
  }: Props = $props();
  const describedBy = $derived([help ? `${id}-help` : '', error ? `${id}-err` : ''].filter(Boolean).join(' ') || undefined);
</script>

<div class="flex flex-col gap-1 {cls}">
  <label for={id} class="text-sm font-semibold {hideLabel ? 'sr-only' : ''}">{label}</label>
  <input
    bind:this={el}
    {id}
    bind:value
    class="field h-9 w-full rounded-md border bg-surface px-3 text-base {error ? 'border-danger' : 'border-border-strong'}"
    aria-invalid={error ? 'true' : undefined}
    aria-describedby={describedBy}
    {...rest}
  />
  {#if help}<p id="{id}-help" class="text-sm text-muted">{help}</p>{/if}
  {#if error}<p id="{id}-err" class="text-sm text-danger" role="alert">{error}</p>{/if}
</div>
