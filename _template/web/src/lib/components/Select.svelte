<script lang="ts">
  import type { HTMLSelectAttributes } from 'svelte/elements';

  type Opt = { value: string; label: string };
  type Props = Omit<HTMLSelectAttributes, 'value'> & {
    label: string;
    options: Opt[];
    value?: string;
    hideLabel?: boolean;
  };
  let { label, options, value = $bindable(''), hideLabel = false, class: cls = '', ...rest }: Props = $props();
  const uid = $props.id();
</script>

<div class="flex flex-col gap-1 {cls}">
  <label for="s-{uid}" class="text-xs text-ink-2 {hideLabel ? 'sr-only' : ''}">{label}</label>
  <select id="s-{uid}" bind:value class="u-input u-select" {...rest}>
    {#each options as o (o.value)}
      <option value={o.value}>{o.label}</option>
    {/each}
  </select>
</div>
