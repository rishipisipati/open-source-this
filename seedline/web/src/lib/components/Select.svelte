<script lang="ts" generics="T extends string | number">
  import type { HTMLSelectAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  interface Option {
    value: T;
    label: string;
  }
  interface Props extends Omit<HTMLSelectAttributes, 'value'> {
    label: string;
    hideLabel?: boolean;
    value: T;
    options: Option[];
    mono?: boolean;
    el?: HTMLSelectElement | null;
  }
  let {
    label,
    hideLabel = false,
    value = $bindable(),
    options,
    mono = false,
    el = $bindable(null),
    id = `sel-${Math.random().toString(36).slice(2, 8)}`,
    class: cls = '',
    ...rest
  }: Props = $props();
</script>

<div class="flex min-w-0 flex-col gap-1 {cls}">
  <label for={id} class="text-xs font-[550] text-fg {hideLabel ? 'sr-only' : ''}">{label}</label>
  <div class="relative">
    <select bind:this={el} {id} bind:value {...rest} class="field h-8 w-full appearance-none pr-7 {mono ? 'num' : ''}">
      {#each options as o (o.value)}
        <option value={o.value}>{o.label}</option>
      {/each}
    </select>
    <span class="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 text-fg-muted"><Icon name="chevron" size={14} /></span>
  </div>
</div>
