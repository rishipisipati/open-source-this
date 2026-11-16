<script lang="ts" module>
  export interface ComboItem {
    id: string;
    label: string;
    secondary?: string;
  }
</script>

<script lang="ts">
  import Icon from './Icon.svelte';
  import { debounce } from '../util';
  let {
    id,
    label,
    hideLabel = false,
    placeholder = 'Search…',
    source,
    value = $bindable(null),
    selected = $bindable([]),
    multiple = false,
    onselect,
    class: cls = '',
    inputEl = $bindable(),
  }: {
    id: string;
    label: string;
    hideLabel?: boolean;
    placeholder?: string;
    /** Static list (client filtered) or async search. */
    source: ComboItem[] | ((q: string) => Promise<ComboItem[]>);
    value?: ComboItem | null;
    selected?: ComboItem[];
    multiple?: boolean;
    onselect?: (item: ComboItem) => void;
    class?: string;
    inputEl?: HTMLInputElement;
  } = $props();

  let q = $state('');
  let open = $state(false);
  let active = $state(0);
  let results = $state<ComboItem[]>([]);
  let loading = $state(false);
  let reqId = 0;
  const listId = $derived(`${id}-list`);

  async function run(query: string) {
    const my = ++reqId;
    if (Array.isArray(source)) {
      const s = query.toLowerCase();
      results = source.filter((i) => !s || i.label.toLowerCase().includes(s) || i.secondary?.toLowerCase().includes(s)).slice(0, 50);
      return;
    }
    loading = true;
    try {
      const r = await source(query);
      if (my === reqId) results = r;
    } catch {
      if (my === reqId) results = [];
    } finally {
      if (my === reqId) loading = false;
    }
  }
  const runSoon = debounce(run, 150);

  function show() {
    if (!open) {
      open = true;
      active = 0;
      run(q);
    }
  }
  function pick(item: ComboItem) {
    if (multiple) {
      if (!selected.some((s) => s.id === item.id)) selected = [...selected, item];
      q = '';
      run('');
    } else {
      value = item;
      q = '';
      open = false;
    }
    onselect?.(item);
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (!open) show();
      else active = Math.min(active + 1, results.length - 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      active = Math.max(active - 1, 0);
    } else if (e.key === 'Enter' && open && results[active]) {
      e.preventDefault();
      pick(results[active]);
    } else if (e.key === 'Escape' && open) {
      e.preventDefault();
      e.stopPropagation();
      open = false;
    } else if (e.key === 'Backspace' && multiple && !q && selected.length) {
      selected = selected.slice(0, -1);
    }
  }
  const shown = $derived(multiple ? results.filter((r) => !selected.some((s) => s.id === r.id)) : results);
  let root: HTMLDivElement | undefined = $state();
</script>

<div class="relative {cls}" bind:this={root} onfocusout={(e) => { if (!root?.contains(e.relatedTarget as Node)) open = false; }}>
  <label for={id} class={hideLabel ? 'sr-only' : 'label'}>{label}</label>
  <div class="field flex h-auto min-h-8 flex-wrap items-center gap-1 px-2 py-1 focus-within:border-focus focus-within:outline-2 focus-within:outline-focus">
    {#if multiple}
      {#each selected as s (s.id)}
        <span class="inline-flex h-5 items-center gap-1 rounded-sm bg-sunken pl-1.5 text-xs">
          {s.label}
          <button type="button" class="rounded-sm px-0.5 text-muted hover:text-fg" aria-label="Remove {s.label}" onclick={() => (selected = selected.filter((x) => x.id !== s.id))}><Icon name="x" size={10} /></button>
        </span>
      {/each}
    {/if}
    <input
      bind:this={inputEl}
      {id}
      role="combobox"
      aria-expanded={open}
      aria-controls={listId}
      aria-autocomplete="list"
      aria-activedescendant={open && shown[active] ? `${id}-opt-${active}` : undefined}
      autocomplete="off"
      class="h-6 min-w-[6ch] flex-1 bg-transparent px-1 text-sm outline-none {!multiple && value ? 'placeholder:text-fg' : 'placeholder:text-faint'}"
      placeholder={!multiple && value ? value.label : placeholder}
      bind:value={q}
      onfocus={show}
      onclick={show}
      oninput={() => { open = true; active = 0; runSoon(q); }}
      onkeydown={key}
    />
    {#if loading}<Icon name="spinner" size={12} class="text-muted" />{/if}
  </div>
  {#if open}
    <ul id={listId} role="listbox" aria-label={label} class="absolute left-0 right-0 z-50 mt-1 max-h-64 overflow-y-auto rounded-md border border-border bg-raised py-1 shadow-md">
      {#each shown as item, i (item.id)}
        <li
          id="{id}-opt-{i}"
          role="option"
          aria-selected={i === active}
          class="flex cursor-pointer items-baseline gap-2 px-3 py-1.5 text-sm {i === active ? 'bg-accent-soft' : ''}"
          onpointerdown={(e) => { e.preventDefault(); pick(item); }}
          onpointermove={() => (active = i)}
        >
          <span class="truncate">{item.label}</span>
          {#if item.secondary}<span class="truncate text-xs text-muted">{item.secondary}</span>{/if}
        </li>
      {:else}
        <li class="px-3 py-2 text-sm text-muted">{loading ? 'Searching…' : 'No matches'}</li>
      {/each}
    </ul>
  {/if}
</div>
