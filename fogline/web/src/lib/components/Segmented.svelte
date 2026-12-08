<script lang="ts" generics="T extends string | number">
  interface Props {
    label: string;
    options: { value: T; label: string }[];
    value: T;
    onchange?: (v: T) => void;
    disabled?: boolean;
    size?: 'md' | 'sm';
  }
  let { label, options, value = $bindable(), onchange, disabled = false, size = 'md' }: Props = $props();
  let buttons: HTMLButtonElement[] = $state([]);

  function pick(v: T) {
    if (disabled || v === value) return;
    value = v;
    onchange?.(v);
  }
  function key(e: KeyboardEvent, i: number) {
    let n = -1;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') n = (i + 1) % options.length;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') n = (i - 1 + options.length) % options.length;
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = options.length - 1;
    if (n < 0) return;
    e.preventDefault();
    e.stopPropagation();
    pick(options[n].value);
    buttons[n]?.focus();
  }
</script>

<div
  role="radiogroup"
  aria-label={label}
  aria-disabled={disabled || undefined}
  class="inline-flex rounded-md border border-line bg-surface p-0.5 {size === 'md' ? 'h-9' : 'h-7'} {disabled ? 'opacity-45' : ''}"
>
  {#each options as o, i (o.value)}
    {@const on = o.value === value}
    <button
      bind:this={buttons[i]}
      type="button"
      role="radio"
      aria-checked={on}
      tabindex={on ? 0 : -1}
      class="num rounded-[5px] px-3 text-sm font-medium {on ? 'bg-surface-3 text-fg' : 'text-muted hover:text-fg'}"
      onclick={() => pick(o.value)}
      onkeydown={(e) => key(e, i)}
    >
      {o.label}
    </button>
  {/each}
</div>
