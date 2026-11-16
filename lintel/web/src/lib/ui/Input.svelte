<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import Field from './Field.svelte';
  let {
    id,
    label,
    help,
    error,
    value = $bindable(''),
    el = $bindable(),
    class: cls = '',
    ...rest
  }: Omit<HTMLInputAttributes, 'value' | 'class'> & { class?: string; id: string; label: string; help?: string; error?: string | null; value?: string; el?: HTMLInputElement } = $props();
</script>

<Field {id} {label} {help} {error} class={cls}>
  {#snippet children({ describedby, invalid })}
    <input bind:this={el} {id} class="field" bind:value aria-describedby={describedby} aria-invalid={invalid ? 'true' : undefined} {...rest} />
  {/snippet}
</Field>
