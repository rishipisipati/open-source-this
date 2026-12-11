<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  type Props = Omit<HTMLInputAttributes, 'value'> & {
    label: string;
    value?: string;
    helper?: string;
    error?: string | null;
    unit?: string;
    numeric?: boolean;
    hideLabel?: boolean;
    el?: HTMLInputElement | null;
  };
  let {
    label,
    value = $bindable(''),
    helper,
    error = null,
    unit,
    numeric = false,
    hideLabel = false,
    id,
    class: cls = '',
    el = $bindable(null),
    type = 'text',
    ...rest
  }: Props = $props();

  // Password fields get a show/hide toggle (hard to type blind, e.g. on a VR headset keyboard).
  const isPassword = $derived(type === 'password');
  let reveal = $state(false);
  const inputType = $derived(isPassword && reveal ? 'text' : type);

  const uid = $props.id();
  const inputId = $derived(id ?? `f-${uid}`);
  const describedBy = $derived(
    [error ? `${inputId}-err` : null, helper ? `${inputId}-help` : null].filter(Boolean).join(' ') || undefined,
  );
</script>

<div class="flex flex-col gap-1 {cls}">
  <label for={inputId} class="text-xs text-ink-2 {hideLabel ? 'sr-only' : ''}">{label}</label>
  <div class="relative">
    <input
      bind:this={el}
      bind:value
      id={inputId}
      type={inputType}
      class="u-input w-full {numeric ? 'num text-right' : ''} {unit || isPassword ? 'pr-12' : ''} {error ? 'u-invalid' : ''}"
      aria-invalid={error ? 'true' : undefined}
      aria-describedby={describedBy}
      {...rest}
    />
    {#if isPassword}
      <button
        type="button"
        class="absolute inset-y-0 right-0 flex w-11 items-center justify-center rounded-r-md text-ink-2 hover:text-ink focus-visible:outline-2 focus-visible:outline-offset-[-2px]"
        aria-label={reveal ? 'Hide password' : 'Show password'}
        aria-pressed={reveal}
        aria-controls={inputId}
        onclick={() => {
          reveal = !reveal;
          el?.focus();
        }}
        data-testid="password-toggle"
      >
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z" />
          <circle cx="12" cy="12" r="3" />
          {#if reveal}<path d="M3 3l18 18" />{/if}
        </svg>
      </button>
    {:else if unit}
      <span class="pointer-events-none absolute inset-y-0 right-2.5 flex items-center text-xs text-ink-3">{unit}</span>
    {/if}
  </div>
  {#if helper}<p id="{inputId}-help" class="text-xs text-ink-3">{helper}</p>{/if}
  {#if error}<p id="{inputId}-err" role="alert" class="text-xs text-danger-ink">{error}</p>{/if}
</div>
