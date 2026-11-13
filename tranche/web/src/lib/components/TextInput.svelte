<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import Field from './Field.svelte';

  interface Props extends Omit<HTMLInputAttributes, 'value'> {
    id: string;
    label: string;
    value: string;
    required?: boolean;
    hint?: string | null;
    error?: string | null;
    warning?: string | null;
    labelHidden?: boolean;
    class?: string;
    inputEl?: HTMLInputElement | null;
  }
  let {
    id,
    label,
    value = $bindable(''),
    required = false,
    hint = null,
    error = null,
    warning = null,
    labelHidden = false,
    class: klass = '',
    inputEl = $bindable(null),
    ...rest
  }: Props = $props();
</script>

<Field {id} {label} {required} {hint} {error} {warning} {labelHidden} class={klass}>
  {#snippet children({ describedBy, invalid })}
    <input
      bind:this={inputEl}
      {id}
      class="input"
      bind:value
      aria-invalid={invalid ? 'true' : undefined}
      aria-describedby={describedBy}
      aria-required={required ? 'true' : undefined}
      {...rest}
    />
  {/snippet}
</Field>
