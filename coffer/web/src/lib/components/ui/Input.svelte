<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  type Props = Omit<HTMLInputAttributes, 'value'> & {
    label?: string;
    /** Visually hide the label (still announced). */
    hideLabel?: boolean;
    value?: string;
    error?: string | null;
    hint?: string;
    el?: HTMLInputElement | null | undefined;
  };
  let {
    label,
    hideLabel = false,
    value = $bindable(''),
    error = null,
    hint,
    id = `in-${Math.random().toString(36).slice(2, 8)}`,
    el = $bindable(),
    class: klass = '',
    ...rest
  }: Props = $props();
  const msgId = $derived(`${id}-msg`);
</script>

<div class="flex flex-col gap-1 {klass}">
  {#if label}
    <label for={id} class={hideLabel ? 'sr-only' : 'text-xs font-semibold text-muted'}>{label}</label>
  {/if}
  <input
    bind:this={el}
    bind:value
    {id}
    class="h-control w-full rounded-md border bg-raised px-2.5 text-sm text-ink placeholder:text-faint disabled:opacity-60
      {error ? 'border-danger' : 'border-line-strong'}"
    aria-invalid={error ? 'true' : undefined}
    aria-describedby={error || hint ? msgId : undefined}
    {...rest}
  />
  {#if error}
    <p id={msgId} class="text-xs text-danger">{error}</p>
  {:else if hint}
    <p id={msgId} class="text-xs text-muted">{hint}</p>
  {/if}
</div>
