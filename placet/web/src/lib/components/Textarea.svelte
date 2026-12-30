<script lang="ts">
  import type { HTMLTextareaAttributes } from 'svelte/elements';

  type Props = Omit<HTMLTextareaAttributes, 'value'> & {
    label: string;
    value?: string;
    helper?: string;
    error?: string | null;
    el?: HTMLTextAreaElement | null;
  };
  let { label, value = $bindable(''), helper, error = null, id, class: cls = '', rows = 3, el = $bindable(null), ...rest }: Props = $props();
  const uid = $props.id();
  const inputId = $derived(id ?? `t-${uid}`);
  const describedBy = $derived(
    [error ? `${inputId}-err` : null, helper ? `${inputId}-help` : null].filter(Boolean).join(' ') || undefined,
  );
</script>

<div class="flex flex-col gap-1 {cls}">
  <label for={inputId} class="text-xs text-ink-2">{label}</label>
  <textarea
    bind:this={el}
    bind:value
    id={inputId}
    {rows}
    class="u-input h-auto resize-y py-1.5 leading-5 {error ? 'u-invalid' : ''}"
    aria-invalid={error ? 'true' : undefined}
    aria-describedby={describedBy}
    {...rest}
  ></textarea>
  {#if helper}<p id="{inputId}-help" class="text-xs text-ink-3">{helper}</p>{/if}
  {#if error}<p id="{inputId}-err" class="text-xs text-danger-ink">{error}</p>{/if}
</div>
