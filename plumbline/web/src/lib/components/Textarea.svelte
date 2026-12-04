<script lang="ts">
  import type { HTMLTextareaAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';

  interface Props extends Omit<HTMLTextareaAttributes, 'value'> {
    label: string;
    help?: string;
    error?: string | null;
    value?: string;
    el?: HTMLTextAreaElement | null;
  }
  let { label, help, error = null, value = $bindable(''), el = $bindable(null), class: cls = '', rows = 3, ...rest }: Props = $props();
  const uid = $props.id();
  const id = 'ta-' + uid;
  const describedBy = $derived([error ? id + '-err' : '', help ? id + '-help' : ''].filter(Boolean).join(' ') || undefined);
</script>

<div class="flex flex-col gap-1 {cls}">
  <label for={id} class="text-xs font-semibold text-fg">{label}</label>
  <textarea
    bind:this={el}
    {id}
    {rows}
    bind:value
    aria-invalid={error ? 'true' : undefined}
    aria-describedby={describedBy}
    class="w-full resize-y rounded-md border bg-surface px-2.5 py-1.5 text-sm text-fg placeholder:text-fg-subtle hover:border-border-strong focus:border-accent focus:shadow-[var(--focus-ring)] focus:outline-none disabled:opacity-60 {error
      ? 'border-danger'
      : 'border-border'}"
    {...rest}
  ></textarea>
  {#if error}<p id="{id}-err" class="flex items-center gap-1 text-xs text-danger-fg"><Icon name="alert" size={13} />{error}</p>{/if}
  {#if help}<p id="{id}-help" class="text-xs text-fg-muted">{help}</p>{/if}
</div>
