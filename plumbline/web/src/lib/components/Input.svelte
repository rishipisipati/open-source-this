<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  import Kbd from './Kbd.svelte';

  interface Props extends Omit<HTMLInputAttributes, 'value'> {
    label?: string;
    hideLabel?: boolean;
    help?: string;
    error?: string | null;
    value?: string | number | null;
    kbdHint?: string;
    icon?: string;
    el?: HTMLInputElement | null;
    mono?: boolean;
    inputClass?: string;
  }
  let {
    label,
    hideLabel = false,
    help,
    error = null,
    value = $bindable(''),
    kbdHint,
    icon,
    el = $bindable(null),
    mono = false,
    class: cls = '',
    inputClass = '',
    id: idProp,
    ...rest
  }: Props = $props();
  const uid = $props.id();
  const id = $derived(idProp ?? 'in-' + uid);
  const describedBy = $derived([error ? id + '-err' : '', help ? id + '-help' : ''].filter(Boolean).join(' ') || undefined);
</script>

<div class="flex flex-col gap-1 {cls}">
  {#if label}
    <label for={id} class="text-xs font-semibold text-fg {hideLabel ? 'sr-only' : ''}">{label}</label>
  {/if}
  <div class="relative flex items-center">
    {#if icon}<span class="pointer-events-none absolute left-2.5 text-fg-subtle"><Icon name={icon} size={15} /></span>{/if}
    <input
      bind:this={el}
      {id}
      bind:value
      aria-invalid={error ? 'true' : undefined}
      aria-describedby={describedBy}
      class="h-8 w-full rounded-md border bg-surface px-2.5 text-sm text-fg placeholder:text-fg-subtle transition-colors hover:border-border-strong focus:border-accent focus:shadow-[var(--focus-ring)] focus:outline-none disabled:opacity-60 {error
        ? 'border-danger'
        : 'border-border'} {icon ? 'pl-8' : ''} {kbdHint ? 'pr-8' : ''} {mono ? 'font-mono tabular' : ''} {inputClass}"
      {...rest}
    />
    {#if kbdHint}<span class="pointer-events-none absolute right-2"><Kbd>{kbdHint}</Kbd></span>{/if}
  </div>
  {#if error}
    <p id="{id}-err" class="flex items-center gap-1 text-xs text-danger-fg"><Icon name="alert" size={13} />{error}</p>
  {/if}
  {#if help}<p id="{id}-help" class="text-xs text-fg-muted">{help}</p>{/if}
</div>
