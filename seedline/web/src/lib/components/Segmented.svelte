<script lang="ts" generics="T extends string | number">
  let {
    label,
    value = $bindable(),
    options,
    onchange,
    size = 'md',
  }: {
    label: string;
    value: T;
    options: { value: T; label: string }[];
    onchange?: (v: T) => void;
    size?: 'sm' | 'md';
  } = $props();

  function pick(v: T) {
    value = v;
    onchange?.(v);
  }
  function onKey(e: KeyboardEvent, i: number) {
    let next = -1;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') next = (i + 1) % options.length;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') next = (i - 1 + options.length) % options.length;
    if (next >= 0) {
      e.preventDefault();
      pick(options[next]!.value);
      const group = (e.currentTarget as HTMLElement).parentElement;
      (group?.children[next] as HTMLElement | undefined)?.focus();
    }
  }
</script>

<div role="radiogroup" aria-label={label} class="inline-flex rounded-md border border-border bg-surface-sunken p-0.5">
  {#each options as o, i (o.value)}
    <button
      type="button"
      role="radio"
      aria-checked={value === o.value}
      tabindex={value === o.value ? 0 : -1}
      class="rounded-sm px-2.5 {size === 'sm' ? 'h-6 text-xs' : 'h-7 text-sm'} transition-colors
        {value === o.value ? 'bg-surface text-fg font-[550] shadow-sm' : 'text-fg-muted hover:text-fg'}"
      onclick={() => pick(o.value)}
      onkeydown={(e) => onKey(e, i)}>{o.label}</button
    >
  {/each}
</div>
