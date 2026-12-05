<script lang="ts" generics="T extends string">
  import type { Snippet } from 'svelte';

  type Opt = { value: T; label: string; swatch?: string };
  let {
    label,
    options,
    value = $bindable(),
    onchange,
    size = 'md',
    item,
    describedby,
  }: {
    label: string;
    options: Opt[];
    value: T;
    onchange?: (v: T) => void;
    size?: 'sm' | 'md';
    item?: Snippet<[Opt]>;
    describedby?: string;
  } = $props();

  let refs: HTMLButtonElement[] = $state([]);

  function pick(v: T) {
    value = v;
    onchange?.(v);
  }
  function onkey(e: KeyboardEvent, i: number) {
    const n = options.length;
    let j = -1;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') j = (i + 1) % n;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') j = (i - 1 + n) % n;
    else if (e.key === 'Home') j = 0;
    else if (e.key === 'End') j = n - 1;
    if (j < 0) return;
    e.preventDefault();
    const o = options[j];
    if (o) pick(o.value);
    refs[j]?.focus();
  }
</script>

<div role="radiogroup" aria-label={label} aria-describedby={describedby} class="u-seg {size === 'sm' ? 'u-seg-sm' : ''}">
  {#each options as o, i (o.value)}
    <button
      bind:this={refs[i]}
      type="button"
      role="radio"
      aria-checked={value === o.value}
      tabindex={value === o.value ? 0 : -1}
      onclick={() => pick(o.value)}
      onkeydown={(e) => onkey(e, i)}
    >
      {#if item}{@render item(o)}{:else}
        {#if o.swatch}<i class="u-swatch" style="background: {o.swatch}"></i>{/if}{o.label}
      {/if}
    </button>
  {/each}
</div>
