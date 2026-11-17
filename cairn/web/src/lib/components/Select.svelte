<script lang="ts">
  import type { HTMLSelectAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLSelectAttributes, 'value'> {
    label: string;
    value?: string;
    options: { value: string; label: string }[];
    hideLabel?: boolean;
    id?: string;
  }
  let {
    label,
    value = $bindable(''),
    options,
    hideLabel = false,
    id = `sel-${Math.random().toString(36).slice(2, 9)}`,
    class: cls = '',
    ...rest
  }: Props = $props();
</script>

<div class="flex flex-col gap-1 {cls}">
  <label for={id} class="text-sm font-semibold {hideLabel ? 'sr-only' : ''}">{label}</label>
  <div class="relative">
    <select {id} bind:value class="field h-9 w-full appearance-none rounded-md border border-border-strong bg-surface pr-9 pl-3 text-base" {...rest}>
      {#each options as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
    </select>
    <svg class="pointer-events-none absolute top-1/2 right-3 size-4 -translate-y-1/2 text-muted" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  </div>
</div>
