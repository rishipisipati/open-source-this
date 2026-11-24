<script lang="ts">
  import type { HTMLTextareaAttributes } from 'svelte/elements';
  // Labelled textarea with helper/error and an optional character counter.
  type Props = Omit<HTMLTextareaAttributes, 'value'> & {
    label: string;
    value?: string;
    helper?: string;
    error?: string | null;
    counter?: boolean;
    mono?: boolean;
  };
  let { label, value = $bindable(''), helper, error = null, counter = false, mono = false, rows = 3, maxlength, class: cls = '', ...rest }: Props = $props();
  const uid = $props.id();
  const id = `t-${uid}`;
  const describedBy = $derived([error ? `${id}-err` : null, helper ? `${id}-help` : null, counter ? `${id}-count` : null].filter(Boolean).join(' ') || undefined);
</script>

<div class="flex flex-col gap-1 {cls}">
  <div class="flex items-center justify-between">
    <label for={id} class="text-xs text-ink-2">{label}</label>
    {#if counter}<span id="{id}-count" class="num text-2xs text-ink-3">{value.length}{maxlength ? ` / ${maxlength}` : ''} characters</span>{/if}
  </div>
  <textarea
    {id}
    {rows}
    {maxlength}
    bind:value
    class="u-input u-textarea w-full {mono ? 'font-mono text-[13px]' : ''} {error ? 'u-invalid' : ''}"
    aria-invalid={error ? 'true' : undefined}
    aria-describedby={describedBy}
    {...rest}
  ></textarea>
  {#if error}<p id="{id}-err" class="text-xs text-danger-ink">{error}</p>{:else if helper}<p id="{id}-help" class="text-xs text-ink-3">{helper}</p>{/if}
</div>
