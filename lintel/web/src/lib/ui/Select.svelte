<script lang="ts">
  import type { HTMLSelectAttributes } from 'svelte/elements';
  import Field from './Field.svelte';
  import Icon from './Icon.svelte';
  type Opt = { value: string; label: string };
  let {
    id, label, help, error, options, value = $bindable(''), class: cls = '', hideLabel = false, ...rest
  }: Omit<HTMLSelectAttributes, 'value' | 'class'> & { class?: string; id: string; label: string; help?: string; error?: string | null; options: Opt[]; value?: string; hideLabel?: boolean } = $props();
</script>

{#snippet sel(describedby: string | undefined, invalid: boolean)}
  <div class="relative">
    <select {id} class="field appearance-none pr-8" bind:value aria-describedby={describedby} aria-invalid={invalid ? 'true' : undefined} aria-label={hideLabel ? label : undefined} {...rest}>
      {#each options as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
    </select>
    <Icon name="chevron-down" size={14} class="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-muted" />
  </div>
{/snippet}

{#if hideLabel}
  <div class={cls}>{@render sel(undefined, !!error)}</div>
{:else}
  <Field {id} {label} {help} {error} class={cls}>
    {#snippet children({ describedby, invalid })}{@render sel(describedby, invalid)}{/snippet}
  </Field>
{/if}
