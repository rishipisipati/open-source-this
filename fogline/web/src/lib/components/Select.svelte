<script lang="ts">
  import type { HTMLSelectAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  interface Props extends Omit<HTMLSelectAttributes, 'value'> {
    label: string;
    hideLabel?: boolean;
    value?: string;
    options: { value: string; label: string }[];
    id: string;
    el?: HTMLSelectElement | null;
  }
  let { label, hideLabel = false, value = $bindable(''), options, id, el = $bindable(null), class: cls = '', ...rest }: Props = $props();
</script>

<div class="flex flex-col gap-1.5 {cls}">
  <label for={id} class={hideLabel ? 'sr-only' : 'text-sm text-muted'}>{label}</label>
  <div class="relative">
    <select
      bind:this={el}
      bind:value
      {id}
      class="h-9 w-full appearance-none rounded-md border border-line bg-surface pr-9 pl-3 text-sm text-fg hover:border-line-strong"
      {...rest}
    >
      {#each options as o (o.value)}
        <option value={o.value}>{o.label}</option>
      {/each}
    </select>
    <span class="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-muted"><Icon name="chevron-down" size={16} /></span>
  </div>
</div>
