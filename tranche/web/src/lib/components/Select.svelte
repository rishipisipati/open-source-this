<script lang="ts">
  import type { HTMLSelectAttributes } from 'svelte/elements';
  import Field from './Field.svelte';

  interface Option {
    value: string;
    label: string;
    disabled?: boolean;
  }
  interface Props extends Omit<HTMLSelectAttributes, 'value'> {
    id: string;
    label: string;
    value: string;
    options: Option[];
    placeholder?: string;
    required?: boolean;
    hint?: string | null;
    error?: string | null;
    labelHidden?: boolean;
    class?: string;
  }
  let {
    id,
    label,
    value = $bindable(''),
    options,
    placeholder,
    required = false,
    hint = null,
    error = null,
    labelHidden = false,
    class: klass = '',
    ...rest
  }: Props = $props();
</script>

<Field {id} {label} {required} {hint} {error} {labelHidden} class={klass}>
  {#snippet children({ describedBy, invalid })}
    <select {id} class="input" bind:value aria-invalid={invalid ? 'true' : undefined} aria-describedby={describedBy} aria-required={required ? 'true' : undefined} {...rest}>
      {#if placeholder !== undefined}<option value="" disabled={required}>{placeholder}</option>{/if}
      {#each options as o (o.value)}
        <option value={o.value} disabled={o.disabled}>{o.label}</option>
      {/each}
    </select>
  {/snippet}
</Field>
