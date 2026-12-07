<script lang="ts">
  import Icon from './Icon.svelte';

  let {
    label,
    options,
    selected = $bindable([]),
    open = $bindable(false),
    searchable = false,
    inline = false,
  }: {
    label: string;
    options: { value: string; count: number; label?: string }[];
    selected: string[];
    open?: boolean;
    searchable?: boolean;
    /** Render the list without a trigger (bottom sheet). */
    inline?: boolean;
  } = $props();

  let root = $state<HTMLDivElement>();
  let filter = $state('');
  const id = `facet-${Math.random().toString(36).slice(2, 8)}`;
  const shown = $derived(
    filter ? options.filter((o) => o.value.toLowerCase().includes(filter.toLowerCase())) : options,
  );
  function toggle(v: string) {
    selected = selected.includes(v) ? selected.filter((x) => x !== v) : [...selected, v];
  }
  function outside(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && open && !inline) {
      e.stopPropagation();
      open = false;
      root?.querySelector<HTMLButtonElement>('button')?.focus();
    }
  }
  $effect(() => {
    if (open && !inline) queueMicrotask(() => root?.querySelector<HTMLInputElement>(`#${id} input`)?.focus());
  });
</script>

<svelte:window onclick={outside} />

{#snippet list()}
  <div {id} class="max-h-72 overflow-y-auto p-1" role="group" aria-label="{label} filter">
    {#if searchable}
      <input
        class="input mb-1 h-7"
        placeholder="Filter {label.toLowerCase()}…"
        aria-label="Filter {label} options"
        bind:value={filter}
      />
    {/if}
    {#each shown as o (o.value)}
      <label
        class="flex cursor-pointer items-center gap-2 rounded-[5px] px-2 py-1.5 text-sm hover:bg-surface-2"
      >
        <input
          type="checkbox"
          checked={selected.includes(o.value)}
          onchange={() => toggle(o.value)}
          class="accent-[var(--h-accent)]"
        />
        <span class="min-w-0 flex-1 truncate">{o.label ?? o.value}</span>
        <span class="mono text-xs text-muted">{o.count}</span>
      </label>
    {:else}
      <p class="px-2 py-1.5 text-xs text-muted">No values.</p>
    {/each}
  </div>
{/snippet}

{#if inline}
  <fieldset class="mb-4">
    <legend class="caps mb-1">{label}</legend>
    {@render list()}
  </fieldset>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="relative" bind:this={root} onkeydown={key}>
    <button
      class="btn btn-secondary btn-sm {selected.length ? 'border-accent' : ''}"
      aria-expanded={open}
      aria-controls={id}
      onclick={() => (open = !open)}
    >
      {label}{#if selected.length}<span
          class="mono rounded-[3px] bg-accent-soft px-1 text-[11px] text-accent"
        >
          {selected.length}
        </span>{/if}
      <Icon name="chevron" size={12} />
    </button>
    {#if open}
      <div
        class="absolute top-full left-0 z-30 mt-1 w-64 rounded-[9px] border border-border bg-surface shadow-2"
      >
        {@render list()}
        {#if selected.length}
          <div class="border-t border-border p-1">
            <button class="btn btn-ghost btn-sm w-full" onclick={() => (selected = [])}>Clear</button>
          </div>
        {/if}
      </div>
    {/if}
  </div>
{/if}
