<script lang="ts" generics="T extends string | number">
  let {
    options,
    value,
    onchange,
    label,
    full = false,
  }: {
    options: { value: T; label: string }[];
    value: T;
    onchange: (v: T) => void;
    label: string;
    full?: boolean;
  } = $props();
  let root: HTMLDivElement;
  function key(e: KeyboardEvent) {
    const i = options.findIndex((o) => o.value === value);
    let n = -1;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') n = (i + 1) % options.length;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') n = (i - 1 + options.length) % options.length;
    if (n < 0) return;
    e.preventDefault();
    onchange(options[n].value);
    queueMicrotask(() => root.querySelectorAll<HTMLButtonElement>('button')[n]?.focus());
  }
</script>

<div
  bind:this={root}
  class="seg {full ? 'grid w-full' : ''}"
  style={full ? `grid-template-columns:repeat(${options.length},1fr)` : ''}
  role="radiogroup"
  aria-label={label}
  tabindex="-1"
  onkeydown={key}
>
  {#each options as o (o.value)}
    <button
      type="button"
      role="radio"
      aria-checked={o.value === value}
      tabindex={o.value === value ? 0 : -1}
      onclick={() => onchange(o.value)}
    >
      {o.label}
    </button>
  {/each}
</div>
