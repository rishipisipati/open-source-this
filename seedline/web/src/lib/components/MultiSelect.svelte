<script lang="ts" generics="T extends string">
  import Icon from './Icon.svelte';

  interface Props {
    label: string;
    values: T[];
    options: { value: T; label: string }[];
    onchange?: (v: T[]) => void;
  }
  let { label, values = $bindable([]), options, onchange }: Props = $props();
  let open = $state(false);
  let root: HTMLDivElement | null = $state(null);
  let button: HTMLButtonElement | null = $state(null);
  const id = `ms-${Math.random().toString(36).slice(2, 8)}`;

  const summary = $derived(
    values.length === 0
      ? 'Any'
      : values.length <= 2
        ? values.map((v) => options.find((o) => o.value === v)?.label ?? v).join(', ')
        : `${values.length} selected`,
  );

  function toggle(v: T) {
    values = values.includes(v) ? values.filter((x) => x !== v) : [...values, v];
    onchange?.(values);
  }
  function clear() {
    values = [];
    onchange?.(values);
  }
  function onWindowClick(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && open) {
      e.preventDefault();
      e.stopPropagation();
      open = false;
      button?.focus();
    }
  }
</script>

<svelte:window onclick={onWindowClick} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="relative" bind:this={root} onkeydown={onKey}>
  <button
    bind:this={button}
    type="button"
    class="field flex h-8 items-center gap-1.5 pr-2 text-sm"
    aria-expanded={open}
    aria-controls={id}
    onclick={() => (open = !open)}
  >
    <span class="text-fg-muted">{label}</span>
    <span class="max-w-40 truncate {values.length ? 'text-fg' : 'text-fg-muted'}">{summary}</span>
    <Icon name="chevron" size={14} />
  </button>
  {#if open}
    <div
      {id}
      role="group"
      aria-label={label}
      class="absolute top-9 left-0 z-30 min-w-48 rounded-md border border-border bg-surface-raised p-1 shadow-md"
    >
      {#each options as o (o.value)}
        <label class="flex h-8 cursor-pointer items-center gap-2 rounded-sm px-2 text-sm hover:bg-surface-sunken">
          <input type="checkbox" class="accent-(--color-accent)" checked={values.includes(o.value)} onchange={() => toggle(o.value)} />
          {o.label}
        </label>
      {/each}
      {#if values.length}
        <button type="button" class="mt-1 h-7 w-full rounded-sm px-2 text-left text-xs text-fg-muted hover:bg-surface-sunken" onclick={clear}>Clear {label.toLowerCase()}</button>
      {/if}
    </div>
  {/if}
</div>
