<script lang="ts">
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Props = HTMLButtonAttributes & {
    checked: boolean;
    label: string;
    onLabel?: string;
    offLabel?: string;
    pending?: boolean;
    disabledReason?: string | null;
    ontoggle?: () => void;
    el?: HTMLButtonElement | null | undefined;
  };
  let {
    checked,
    label,
    onLabel = 'Allow',
    offLabel = 'Block',
    pending = false,
    disabledReason = null,
    ontoggle,
    el = $bindable(),
    class: klass = '',
    ...rest
  }: Props = $props();
</script>

<button
  bind:this={el}
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  aria-disabled={disabledReason ? 'true' : undefined}
  title={disabledReason ?? undefined}
  class="group inline-flex h-7 items-center gap-2 rounded-md px-1.5 text-sm {disabledReason ? 'opacity-45' : 'hover:bg-raised'} {klass}"
  onclick={() => {
    if (!disabledReason) ontoggle?.();
  }}
  {...rest}
>
  <span class="relative inline-flex h-4.5 w-8 shrink-0 items-center rounded-pill border transition-colors duration-(--duration-fast)
    {checked ? 'border-accent bg-accent' : 'hatch-blocked border-blocked'}">
    <span class="absolute size-3.5 rounded-pill bg-raised shadow-pop transition-transform duration-(--duration-fast) {checked ? 'translate-x-3.75' : 'translate-x-0.5'}"></span>
  </span>
  <span class="w-10 text-left font-semibold {checked ? 'text-ink' : 'text-blocked'}">{checked ? onLabel : offLabel}</span>
  {#if pending}<span class="size-2 rounded-pill bg-preview" title="Pending change"><span class="sr-only">(pending)</span></span>{/if}
</button>
