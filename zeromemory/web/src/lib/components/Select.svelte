<script lang="ts">
  import type { HTMLSelectAttributes } from 'svelte/elements';

  type Opt = { value: string; label: string; disabled?: boolean };
  type Props = Omit<HTMLSelectAttributes, 'value'> & {
    label: string;
    options: Opt[];
    value?: string;
    hideLabel?: boolean;
    helper?: string;
    error?: string | null;
  };
  let { label, options, value = $bindable(''), hideLabel = false, helper, error = null, class: cls = '', ...rest }: Props = $props();
  const uid = $props.id();
  const describedBy = $derived([error ? `s-${uid}-err` : null, !error && helper ? `s-${uid}-help` : null].filter(Boolean).join(' ') || undefined);
</script>

<div class="flex flex-col gap-1 {cls}">
  <label for="s-{uid}" class="text-xs text-ink-2 {hideLabel ? 'sr-only' : ''}">{label}</label>
  <select
    id="s-{uid}"
    bind:value
    class="u-input u-select {error ? 'u-invalid' : ''}"
    aria-invalid={error ? 'true' : undefined}
    aria-describedby={describedBy}
    {...rest}
  >
    {#each options as o (o.value)}
      <option value={o.value} disabled={o.disabled}>{o.label}</option>
    {/each}
  </select>
  {#if error}<p id="s-{uid}-err" class="text-xs text-danger-ink">{error}</p>{:else if helper}<p id="s-{uid}-help" class="text-xs text-ink-3">{helper}</p>{/if}
</div>
