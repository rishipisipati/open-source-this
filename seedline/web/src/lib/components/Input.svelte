<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLInputAttributes, 'value'> {
    label?: string;
    hideLabel?: boolean;
    helper?: string;
    error?: string | null;
    value?: string | number | null;
    numeric?: boolean;
    unit?: string;
    el?: HTMLInputElement | null;
  }
  let {
    label,
    hideLabel = false,
    helper,
    error = null,
    value = $bindable(''),
    numeric = false,
    unit,
    el = $bindable(null),
    'aria-describedby': extraDescribedBy,
    id = `in-${Math.random().toString(36).slice(2, 8)}`,
    class: cls = '',
    ...rest
  }: Props = $props();
  const describedBy = $derived(
    [error ? `${id}-err` : helper ? `${id}-help` : null, extraDescribedBy].filter(Boolean).join(' ') || undefined,
  );
</script>

<div class="flex min-w-0 flex-col gap-1 {cls}">
  {#if label}
    <label for={id} class="text-xs font-[550] text-fg {hideLabel ? 'sr-only' : ''}">{label}</label>
  {/if}
  <div class="relative">
    <input
      bind:this={el}
      {id}
      bind:value
      {...rest}
      aria-invalid={error ? 'true' : undefined}
      aria-describedby={describedBy}
      class="field h-8 w-full {numeric ? 'num text-right' : ''} {unit ? (numeric ? 'pr-6' : 'pl-6') : ''}
        {error ? 'border-danger' : ''}"
    />
    {#if unit}
      <span class="pointer-events-none absolute top-1/2 -translate-y-1/2 text-xs text-fg-muted num {numeric ? 'right-2' : 'left-2'}">{unit}</span>
    {/if}
  </div>
  {#if error}
    <p id="{id}-err" class="text-xs text-danger-fg">{error}</p>
  {:else if helper}
    <p id="{id}-help" class="text-xs text-fg-muted">{helper}</p>
  {/if}
</div>
