<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';
  import Spinner from './Spinner.svelte';
  import { pushLayer } from '../../layers';

  /**
   * ARIA 1.2 combobox with a (optionally grouped) listbox popup. The parent owns filtering:
   * `onquery` fires on input; `items` is the current option list.
   */
  let {
    label,
    hideLabel = false,
    placeholder = '',
    items,
    getKey,
    getText,
    groupOf,
    groupOrder = [],
    option,
    onquery,
    onpick,
    query = $bindable(''),
    loading = false,
    emptyText = 'No matches',
    id = `cb-${Math.random().toString(36).slice(2, 8)}`,
    input = $bindable(null),
    icon,
    kbdHint,
    clearOnPick = false,
    class: klass = '',
    inputClass = '',
    disabled = false,
    onkeydownExtra,
  }: {
    label: string;
    hideLabel?: boolean;
    placeholder?: string;
    items: T[];
    getKey: (t: T) => string;
    getText: (t: T) => string;
    groupOf?: (t: T) => string;
    groupOrder?: string[];
    option?: Snippet<[T, boolean]>;
    onquery?: (q: string) => void;
    onpick: (t: T) => void;
    query?: string;
    loading?: boolean;
    emptyText?: string;
    id?: string;
    input?: HTMLInputElement | null;
    icon?: Snippet;
    kbdHint?: Snippet;
    clearOnPick?: boolean;
    class?: string;
    inputClass?: string;
    disabled?: boolean;
    onkeydownExtra?: (e: KeyboardEvent) => void;
  } = $props();

  let open = $state(false);
  let active = $state(0);
  let popLayer: (() => void) | null = null;

  const groups = $derived.by(() => {
    if (!groupOf) return [{ name: '', items }];
    const m = new Map<string, T[]>();
    for (const it of items) {
      const g = groupOf(it);
      if (!m.has(g)) m.set(g, []);
      m.get(g)!.push(it);
    }
    const names = [...m.keys()].sort((a, b) => {
      const ia = groupOrder.indexOf(a);
      const ib = groupOrder.indexOf(b);
      return (ia < 0 ? 99 : ia) - (ib < 0 ? 99 : ib);
    });
    return names.map((name) => ({ name, items: m.get(name)! }));
  });
  const flat = $derived(groups.flatMap((g) => g.items));
  const optId = (i: number) => `${id}-opt-${i}`;

  $effect(() => {
    if (active >= flat.length) active = Math.max(0, flat.length - 1);
  });

  function setOpen(v: boolean) {
    if (v === open) return;
    open = v;
    if (v) popLayer = pushLayer(() => setOpen(false));
    else {
      popLayer?.();
      popLayer = null;
    }
  }

  function pick(t: T) {
    onpick(t);
    query = clearOnPick ? '' : getText(t);
    setOpen(false);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (!open) setOpen(true);
      else active = Math.min(flat.length - 1, active + 1);
      scrollActive();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      active = Math.max(0, active - 1);
      scrollActive();
    } else if (e.key === 'Enter') {
      const cur = flat[active];
      if (open && cur !== undefined) {
        e.preventDefault();
        pick(cur);
      }
    } else if (e.key === 'Escape') {
      if (open) {
        e.preventDefault();
        e.stopPropagation();
        setOpen(false);
      }
    } else if (e.key === 'Tab') {
      setOpen(false);
    }
    onkeydownExtra?.(e);
  }

  function scrollActive() {
    queueMicrotask(() => document.getElementById(optId(active))?.scrollIntoView({ block: 'nearest' }));
  }

  $effect(() => () => popLayer?.());
</script>

<div class="relative {klass}">
  <label for={id} class={hideLabel ? 'sr-only' : 'mb-1 block text-xs font-semibold text-muted'}>{label}</label>
  <div class="relative flex items-center">
    {#if icon}<span class="pointer-events-none absolute left-2.5 text-muted">{@render icon()}</span>{/if}
    <input
      bind:this={input}
      {id}
      type="text"
      role="combobox"
      autocomplete="off"
      spellcheck="false"
      aria-expanded={open}
      aria-controls="{id}-list"
      aria-autocomplete="list"
      aria-activedescendant={open && flat.length ? optId(active) : undefined}
      {placeholder}
      {disabled}
      bind:value={query}
      class="h-control w-full rounded-md border border-line-strong bg-raised pr-8 text-sm text-ink placeholder:text-faint disabled:opacity-45 {icon ? 'pl-8' : 'pl-2.5'} {inputClass}"
      oninput={() => {
        active = 0;
        setOpen(true);
        onquery?.(query);
      }}
      onfocus={() => {
        onquery?.(query);
        setOpen(true);
      }}
      onblur={() => setTimeout(() => setOpen(false), 120)}
      {onkeydown}
    />
    <span class="pointer-events-none absolute right-2 flex items-center text-muted">
      {#if loading}<Spinner />{:else if kbdHint}{@render kbdHint()}{:else}
        <svg width="14" height="14" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9.5l6 6 6-6" fill="none" stroke="currentColor" stroke-width="2" /></svg>
      {/if}
    </span>
  </div>
  {#if open}
    <div
      id="{id}-list"
      role="listbox"
      aria-label={label}
      class="fade-in absolute top-full right-0 left-0 z-40 mt-1 max-h-80 overflow-y-auto rounded-md border border-line bg-raised py-1 shadow-pop"
    >
      {#if flat.length === 0}
        <div class="px-3 py-2 text-sm text-muted">{loading ? 'Searching' : emptyText}</div>
      {/if}
      {#each groups as g (g.name)}
        <div role="group" aria-labelledby={g.name ? `${id}-g-${g.name}` : undefined}>
          {#if g.name}
            <div id="{id}-g-{g.name}" class="px-3 pt-2 pb-1 text-2xs font-semibold tracking-wide text-muted uppercase" role="presentation">{g.name}</div>
          {/if}
          {#each g.items as it (getKey(it))}
            {@const i = flat.indexOf(it)}
            <div
              id={optId(i)}
              role="option"
              aria-selected={i === active}
              tabindex="-1"
              class="flex min-h-7 cursor-pointer items-center gap-2 px-3 py-1 text-sm {i === active ? 'bg-accent-soft' : ''}"
              onmousedown={(e) => e.preventDefault()}
              onclick={() => pick(it)}
              onkeydown={() => {}}
              onmousemove={() => (active = i)}
            >
              {#if option}{@render option(it, i === active)}{:else}{getText(it)}{/if}
            </div>
          {/each}
        </div>
      {/each}
    </div>
  {/if}
</div>
