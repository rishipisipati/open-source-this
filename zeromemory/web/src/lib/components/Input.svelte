<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  type Props = Omit<HTMLInputAttributes, 'value'> & {
    label: string;
    value?: string;
    helper?: string;
    error?: string | null;
    unit?: string;
    numeric?: boolean;
    hideLabel?: boolean;
    el?: HTMLInputElement | null;
  };
  let {
    label,
    value = $bindable(''),
    helper,
    error = null,
    unit,
    numeric = false,
    hideLabel = false,
    id,
    class: cls = '',
    el = $bindable(null),
    ...rest
  }: Props = $props();

  const uid = $props.id();
  const inputId = $derived(id ?? `f-${uid}`);
  const describedBy = $derived(
    [error ? `${inputId}-err` : null, !error && helper ? `${inputId}-help` : null].filter(Boolean).join(' ') || undefined,
  );
</script>

<div class="flex flex-col gap-1 {cls}">
  <label for={inputId} class="text-xs text-ink-2 {hideLabel ? 'sr-only' : ''}">{label}</label>
  <div class="relative">
    <input
      bind:this={el}
      bind:value
      id={inputId}
      class="u-input w-full {numeric ? 'num text-right' : ''} {unit ? 'pr-12' : ''} {error ? 'u-invalid' : ''}"
      aria-invalid={error ? 'true' : undefined}
      aria-describedby={describedBy}
      {...rest}
    />
    {#if unit}
      <span class="pointer-events-none absolute inset-y-0 right-2.5 flex items-center text-xs text-ink-3">{unit}</span>
    {/if}
  </div>
  {#if error}<p id="{inputId}-err" role="alert" class="text-xs text-danger-ink">{error}</p>{:else if helper}<p id="{inputId}-help" class="text-xs text-ink-3">{helper}</p>{/if}
</div>
