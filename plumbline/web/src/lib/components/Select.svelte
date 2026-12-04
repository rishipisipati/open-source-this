<script lang="ts">
  import type { HTMLSelectAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  type Opt = { value: string | number; label: string; disabled?: boolean };
  interface Props extends Omit<HTMLSelectAttributes, 'value'> {
    label?: string;
    hideLabel?: boolean;
    options: Opt[];
    value?: string | number | null;
    placeholder?: string;
    variant?: 'field' | 'chip';
    active?: boolean;
    el?: HTMLSelectElement | null;
  }
  let {
    label,
    hideLabel = false,
    options,
    value = $bindable(''),
    placeholder,
    variant = 'field',
    active = false,
    el = $bindable(null),
    class: cls = '',
    ...rest
  }: Props = $props();
  const uid = $props.id();
  const id = 'sel-' + uid;
</script>

<div class="flex flex-col gap-1 {cls}">
  {#if label}<label for={id} class="text-xs font-semibold text-fg {hideLabel || variant === 'chip' ? 'sr-only' : ''}">{label}</label>{/if}
  <div class="relative flex items-center">
    <select
      bind:this={el}
      {id}
      bind:value
      class={variant === 'chip'
        ? `h-7 [field-sizing:content] appearance-none rounded-pill border pr-7 pl-3 text-xs font-semibold transition-colors hover:border-border-strong focus:border-accent focus:outline-none ${active ? 'border-accent bg-accent-soft text-accent-fg' : 'border-border bg-surface-2 text-fg-muted'}`
        : 'h-8 w-full appearance-none rounded-md border border-border bg-surface pr-8 pl-2.5 text-sm text-fg hover:border-border-strong focus:border-accent focus:shadow-[var(--focus-ring)] focus:outline-none disabled:opacity-60'}
      {...rest}
    >
      {#if placeholder !== undefined}<option value="">{placeholder}</option>{/if}
      {#each options as o (o.value)}<option value={o.value} disabled={o.disabled}>{o.label}</option>{/each}
    </select>
    <span class="pointer-events-none absolute right-2 text-fg-subtle"><Icon name="chevronDown" size={14} /></span>
  </div>
</div>
