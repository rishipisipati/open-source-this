<script lang="ts">
  import type { HTMLTextareaAttributes } from 'svelte/elements';
  import Field from './Field.svelte';
  let {
    id, label, help, error, value = $bindable(''), class: cls = '', ...rest
  }: Omit<HTMLTextareaAttributes, 'value' | 'class'> & { class?: string; id: string; label: string; help?: string; error?: string | null; value?: string } = $props();
</script>

<Field {id} {label} {help} {error} class={cls}>
  {#snippet children({ describedby, invalid })}
    <textarea {id} class="field h-auto py-2 font-mono text-xs" rows="3" bind:value aria-describedby={describedby} aria-invalid={invalid ? 'true' : undefined} {...rest}></textarea>
  {/snippet}
</Field>
