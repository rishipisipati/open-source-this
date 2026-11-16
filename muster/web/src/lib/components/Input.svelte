<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  type Props = Omit<HTMLInputAttributes, 'value' | 'size'> & {
    label?: string;
    hideLabel?: boolean;
    error?: string | null;
    hint?: string;
    mono?: boolean;
    value?: string | number | null;
    el?: HTMLInputElement | null;
    size?: 'md' | 'lg';
    invalid?: boolean;
    describedby?: string;
  };
  let {
    label,
    hideLabel = false,
    error = null,
    hint,
    mono = false,
    value = $bindable(''),
    el = $bindable(null),
    id = `in-${Math.random().toString(36).slice(2, 8)}`,
    size = 'md',
    invalid = false,
    describedby,
    class: cls = '',
    ...rest
  }: Props = $props();
  const describedBy = $derived([error ? `${id}-err` : '', hint ? `${id}-hint` : '', describedby ?? ''].filter(Boolean).join(' ') || undefined);
</script>

<div class="field {cls}">
  {#if label}<label for={id} class:sr-only={hideLabel}>{label}</label>{/if}
  <input
    bind:this={el}
    bind:value
    {id}
    class="input input-{size}"
    class:mono
    aria-invalid={error || invalid ? 'true' : undefined}
    aria-describedby={describedBy}
    {...rest}
  />
  {#if hint}<p id="{id}-hint" class="hint">{hint}</p>{/if}
  {#if error}<p id="{id}-err" class="err">{error}</p>{/if}
</div>

<style>
  .field { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  label { font-size: var(--text-xs); font-weight: 500; color: var(--fg-muted); }
  .input {
    height: var(--spacing-control); background: var(--surface); border: 1px solid var(--line-strong);
    border-radius: var(--radius-sm); padding: 0 10px; color: var(--fg); font-size: var(--text-sm); width: 100%;
    min-width: 0;
  }
  .input-lg { height: var(--spacing-control-lg); font-size: var(--text-base); }
  .input:hover { border-color: var(--fg-subtle-text); }
  .input:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 0; border-color: var(--line-strong); }
  .input::placeholder { color: var(--fg-subtle-text); }
  .input:disabled { opacity: 0.6; }
  .input[aria-invalid='true'] { border-color: var(--crit); }
  .input.mono { font-family: var(--font-mono); font-size: 12px; }
  .err { color: var(--crit-fg); font-size: var(--text-xs); margin: 0; }
  .hint { color: var(--fg-subtle-text); font-size: var(--text-xs); margin: 0; }
</style>
