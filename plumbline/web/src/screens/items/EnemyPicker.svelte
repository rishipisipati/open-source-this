<script lang="ts">
  import { api, unwrap, type ItemSummary } from '../../lib/api/client';
  import Icon from '../../lib/components/Icon.svelte';

  interface Props {
    value: number[];
    codes: Map<number, string>;
    selfId: number | null;
    disabled?: boolean;
  }
  let { value = $bindable(), codes, selfId, disabled = false }: Props = $props();
  const uid = $props.id();
  const id = 'enemy-' + uid;
  let term = $state('');
  let open = $state(false);
  let results = $state<ItemSummary[]>([]);
  let active = $state(0);
  let busy = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;

  function search() {
    clearTimeout(timer);
    const t = term.trim();
    if (!t) {
      results = [];
      open = false;
      return;
    }
    timer = setTimeout(async () => {
      const my = ++seq;
      busy = true;
      try {
        const r = await unwrap(api.GET('/api/items', { params: { query: { q: t, limit: 8 } } }));
        if (my !== seq) return;
        results = r.items.filter((i) => i.id !== selfId);
        r.items.forEach((i) => codes.set(i.id, i.code));
        active = 0;
        open = true;
      } catch {
        results = [];
      } finally {
        busy = false;
      }
    }, 150);
  }
  function pick(it: ItemSummary) {
    if (!value.includes(it.id)) value = [...value, it.id];
    term = '';
    open = false;
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (!open && results.length) open = true;
      active = Math.min(results.length - 1, active + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      active = Math.max(0, active - 1);
    } else if (e.key === 'Enter' && open && results[active]) {
      e.preventDefault();
      pick(results[active]);
    } else if (e.key === 'Escape' && open) {
      e.preventDefault();
      e.stopPropagation();
      open = false;
    }
  }
</script>

<div class="flex flex-col gap-1">
  <label for={id} class="text-xs font-semibold text-fg">Enemies</label>
  {#if value.length}
    <ul class="flex flex-wrap gap-1.5" aria-label="Enemy items">
      {#each value as e (e)}
        <li class="inline-flex h-6 items-center gap-1 rounded-pill border border-border bg-surface-2 pr-1 pl-2.5 font-mono text-xs text-fg">
          {codes.get(e) ?? '#' + e}
          {#if !disabled}
            <button type="button" class="inline-flex size-4.5 items-center justify-center rounded-full text-fg-muted hover:bg-surface-3 hover:text-fg" aria-label="Remove enemy {codes.get(e) ?? e}" onclick={() => (value = value.filter((x) => x !== e))}
              ><Icon name="x" size={12} /></button
            >
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  <div class="relative">
    <input
      {id}
      type="text"
      role="combobox"
      aria-expanded={open}
      aria-controls="{id}-list"
      aria-autocomplete="list"
      aria-activedescendant={open && results[active] ? `${id}-opt-${results[active].id}` : undefined}
      aria-describedby="{id}-help"
      autocomplete="off"
      {disabled}
      placeholder="Search by item ID, e.g. PL-0231"
      class="h-8 w-full rounded-md border border-border bg-surface px-2.5 font-mono text-sm text-fg placeholder:font-sans placeholder:text-fg-subtle hover:border-border-strong focus:border-accent focus:shadow-[var(--focus-ring)] focus:outline-none disabled:opacity-60"
      bind:value={term}
      oninput={search}
      {onkeydown}
      onblur={() => setTimeout(() => (open = false), 150)}
    />
    {#if open}
      <ul id="{id}-list" role="listbox" aria-label="Matching items" class="absolute top-9 right-0 left-0 z-10 max-h-64 overflow-auto rounded-md border border-border bg-surface p-1 shadow-md">
        {#each results as r, i (r.id)}
          <li
            id="{id}-opt-{r.id}"
            role="option"
            aria-selected={i === active}
            class="flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5 text-sm {i === active ? 'bg-accent-soft' : ''}"
            onmousedown={(e) => {
              e.preventDefault();
              pick(r);
            }}
          >
            <span class="num font-medium text-fg">{r.code}</span><span class="truncate text-fg-muted">{r.stem_preview}</span>
            {#if value.includes(r.id)}<Icon name="check" class="ml-auto text-accent-fg" />{/if}
          </li>
        {:else}
          <li class="px-2 py-1.5 text-sm text-fg-muted">{busy ? 'Searching...' : 'No items match.'}</li>
        {/each}
      </ul>
    {/if}
  </div>
  <p id="{id}-help" class="text-xs text-fg-muted">Enemy items never appear on the same form.</p>
</div>
