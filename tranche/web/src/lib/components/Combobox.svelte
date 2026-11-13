<script lang="ts">
  /** ARIA 1.2 combobox with listbox popup, type-ahead filter, swatches and an optional create row. */
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Plus from '@lucide/svelte/icons/plus';
  import Field from './Field.svelte';
  import Swatch from './Swatch.svelte';

  export interface ComboOption {
    value: string;
    label: string;
    meta?: string;
    swatch?: number | 'pool' | null;
    disabled?: boolean;
  }

  interface Props {
    id: string;
    label: string;
    value: string;
    options: ComboOption[];
    placeholder?: string;
    required?: boolean;
    hint?: string | null;
    error?: string | null;
    createLabel?: (typed: string) => string;
    oncreate?: (typed: string) => void;
    onchange?: (v: string) => void;
    loading?: boolean;
    class?: string;
    inputEl?: HTMLInputElement | null;
  }
  let {
    id,
    label,
    value = $bindable(''),
    options,
    placeholder = 'Type to search',
    required = false,
    hint = null,
    error = null,
    createLabel,
    oncreate,
    onchange,
    loading = false,
    class: klass = '',
    inputEl = $bindable(null),
  }: Props = $props();

  let open = $state(false);
  let query = $state('');
  let editing = $state(false);
  let active = $state(0);

  const selected = $derived(options.find((o) => o.value === value) ?? null);
  const shown = $derived(editing ? query : (selected?.label ?? ''));
  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!editing || !q) return options;
    return options.filter((o) => o.label.toLowerCase().includes(q) || (o.meta ?? '').toLowerCase().includes(q));
  });
  const canCreate = $derived(!!oncreate && editing && query.trim().length > 0 && !options.some((o) => o.label.toLowerCase() === query.trim().toLowerCase()));
  const rows = $derived(filtered.length + (canCreate ? 1 : 0));

  function choose(o: ComboOption) {
    if (o.disabled) return;
    value = o.value;
    onchange?.(o.value);
    editing = false;
    open = false;
    query = '';
  }
  function create() {
    const t = query.trim();
    open = false;
    editing = false;
    query = '';
    oncreate?.(t);
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (!open) open = true;
      else active = Math.min(rows - 1, active + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      active = Math.max(0, active - 1);
    } else if (e.key === 'Enter') {
      if (!open) return;
      e.preventDefault();
      const o = filtered[active];
      if (o) choose(o);
      else if (canCreate) create();
    } else if (e.key === 'Escape') {
      if (open) {
        e.preventDefault();
        e.stopPropagation();
        open = false;
        editing = false;
        query = '';
      }
    } else if (e.key === 'Home' && open) {
      active = 0;
    } else if (e.key === 'End' && open) {
      active = rows - 1;
    }
  }
  $effect(() => {
    void query;
    active = 0;
  });
</script>

<Field {id} {label} {required} {hint} {error} class={klass}>
  {#snippet children({ describedBy, invalid })}
    <div class="relative">
      <div class="input flex items-center gap-2 {invalid ? 'invalid' : ''}">
        {#if selected && !editing && selected.swatch !== undefined}<Swatch index={selected.swatch} />{/if}
        <input
          bind:this={inputEl}
          {id}
          role="combobox"
          aria-expanded={open}
          aria-controls="{id}-list"
          aria-autocomplete="list"
          aria-activedescendant={open && rows > 0 ? `${id}-opt-${active}` : undefined}
          aria-invalid={invalid ? 'true' : undefined}
          aria-describedby={describedBy}
          aria-required={required ? 'true' : undefined}
          autocomplete="off"
          class="h-full w-full min-w-0 bg-transparent text-sm outline-none placeholder:text-text-muted"
          placeholder={loading ? 'Loading…' : placeholder}
          value={shown}
          oninput={(e) => {
            editing = true;
            query = e.currentTarget.value;
            open = true;
          }}
          onfocus={() => (open = false)}
          onclick={() => (open = !open)}
          onblur={() =>
            setTimeout(() => {
              open = false;
              editing = false;
              query = '';
            }, 120)}
          {onkeydown}
        />
        <ChevronDown size={16} strokeWidth={1.6} class="shrink-0 text-text-muted" aria-hidden="true" />
      </div>
      {#if open}
        <ul
          id="{id}-list"
          role="listbox"
          aria-label={label}
          class="absolute top-full right-0 left-0 z-40 mt-1 max-h-64 overflow-auto rounded-md border border-border bg-surface-raised py-1 shadow-md"
        >
          {#each filtered as o, i (o.value)}
            <li
              id="{id}-opt-{i}"
              role="option"
              aria-selected={o.value === value}
              aria-disabled={o.disabled ? 'true' : undefined}
              class="flex h-8 cursor-pointer items-center gap-2 px-2.5 text-sm {i === active ? 'bg-accent-soft' : ''} {o.disabled ? 'opacity-50' : ''}"
              onmousedown={(e) => {
                e.preventDefault();
                choose(o);
              }}
              onmousemove={() => (active = i)}
            >
              {#if o.swatch !== undefined}<Swatch index={o.swatch} />{/if}
              <span class="truncate">{o.label}</span>
              {#if o.meta}<span class="num ml-auto shrink-0 text-xs text-text-muted">{o.meta}</span>{/if}
            </li>
          {/each}
          {#if canCreate}
            <li
              id="{id}-opt-{filtered.length}"
              role="option"
              aria-selected="false"
              class="flex h-8 cursor-pointer items-center gap-2 px-2.5 text-sm font-medium text-accent {active === filtered.length ? 'bg-accent-soft' : ''}"
              onmousedown={(e) => {
                e.preventDefault();
                create();
              }}
            >
              <Plus size={14} strokeWidth={1.6} aria-hidden="true" />{createLabel ? createLabel(query.trim()) : `Create “${query.trim()}”`}
            </li>
          {/if}
          {#if rows === 0}
            <li class="px-2.5 py-2 text-sm text-text-muted" role="presentation">No matches for “{query}”.</li>
          {/if}
        </ul>
      {/if}
    </div>
  {/snippet}
</Field>
