<script lang="ts" generics="T extends string">
  interface Props {
    label: string;
    options: { value: T; label: string; disabled?: boolean; hint?: string }[];
    value: T;
    onchange?: (v: T) => void;
    size?: 'sm' | 'md';
    hideLabel?: boolean;
  }
  let { label, options, value = $bindable(), onchange, size = 'md', hideLabel = true }: Props = $props();
  const id = `seg-${Math.random().toString(36).slice(2, 9)}`;
  let group: HTMLDivElement | undefined = $state();

  function select(v: T, focus = false) {
    value = v;
    onchange?.(v);
    if (focus) {
      queueMicrotask(() => group?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus());
    }
  }
  function onkeydown(e: KeyboardEvent) {
    const enabled = options.filter((o) => !o.disabled);
    const i = enabled.findIndex((o) => o.value === value);
    let n = -1;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') n = (i + 1) % enabled.length;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') n = (i - 1 + enabled.length) % enabled.length;
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = enabled.length - 1;
    if (n >= 0) {
      e.preventDefault();
      const o = enabled[n];
      if (o) select(o.value, true);
    }
  }
</script>

<div class="flex items-center gap-2">
  <span id={id} class={hideLabel ? 'sr-only' : 'text-sm font-semibold'}>{label}</span>
  <div bind:this={group} role="radiogroup" aria-labelledby={id} tabindex="-1" class="inline-flex rounded-md border border-border-strong bg-surface p-0.5" {onkeydown}>
    {#each options as o (o.value)}
      {@const on = o.value === value}
      <button
        type="button"
        role="radio"
        aria-checked={on}
        aria-disabled={o.disabled ? 'true' : undefined}
        title={o.hint}
        tabindex={on ? 0 : -1}
        class="rounded-sm font-semibold transition-colors duration-200 {size === 'sm' ? 'h-7 px-2.5 text-xs' : 'h-8 px-3 text-sm'} {on
          ? 'bg-accent text-on-accent'
          : 'text-text hover:bg-bg-sunk'} {o.disabled ? 'cursor-not-allowed opacity-45' : 'cursor-pointer'}"
        onclick={() => !o.disabled && select(o.value)}
      >
        {o.label}
      </button>
    {/each}
  </div>
</div>
