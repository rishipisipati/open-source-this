<script lang="ts" module>
  export interface Command {
    label: string;
    hint?: string;
    keywords?: string;
    run: () => void;
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import { api, unwrap, reason } from '../api/client';
  import type { Example, GraphSummary } from '../api/types';
  import { router } from '../router.svelte';
  import { theme } from '../stores/theme.svelte';
  import { toasts } from '../stores/toast.svelte';
  import Kbd from './Kbd.svelte';

  // Ctrl+K command palette: screen actions, your graphs (search), examples, theme.
  let { open = $bindable(false), actions }: { open: boolean; actions: Command[] } = $props();

  let q = $state('');
  let active = $state(0);
  let inputEl: HTMLInputElement | null = $state(null);
  let graphs = $state<GraphSummary[]>([]);
  let examples = $state<Example[]>([]);
  let trigger: HTMLElement | null = null;
  const uid = $props.id();

  async function fromExample(ex: Example) {
    try {
      const g = await unwrap(api.POST('/api/graphs', { body: { title: ex.title, state: ex.state, sample: ex.sample } }));
      router.go(`/g/${g.id}`);
    } catch (e) {
      toasts.error(`Could not create the graph. ${reason(e)}`);
    }
  }

  $effect(() => {
    if (!open) return;
    trigger = document.activeElement as HTMLElement | null;
    q = '';
    active = 0;
    void tick().then(() => inputEl?.focus());
    if (examples.length === 0) void unwrap(api.GET('/api/examples')).then((x) => (examples = x)).catch(() => {});
    return () => {
      if (trigger && document.contains(trigger)) trigger.focus();
    };
  });

  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    if (!open) return;
    const query = q.trim();
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      void unwrap(api.GET('/api/graphs', { params: { query: { q: query || undefined, limit: 8 } } }))
        .then((r) => (graphs = r.items))
        .catch(() => (graphs = []));
    }, 120);
    return () => clearTimeout(searchTimer);
  });

  type Item = Command & { group: string };
  const items = $derived.by((): Item[] => {
    const n = q.trim().toLowerCase();
    const m = (c: Command) => !n || `${c.label} ${c.keywords ?? ''}`.toLowerCase().includes(n);
    const out: Item[] = [];
    for (const a of actions) if (m(a)) out.push({ ...a, group: 'Actions' });
    for (const g of graphs) out.push({ label: g.title, group: 'Graphs', run: () => router.go(`/g/${g.id}`) });
    for (const ex of examples) {
      const c = { label: ex.title, keywords: 'example', run: () => void fromExample(ex) };
      if (m(c)) out.push({ ...c, group: 'Examples' });
    }
    for (const [mode, label] of [
      ['light', 'Light theme'],
      ['dark', 'Dark theme'],
      ['system', 'System theme'],
    ] as const) {
      const c = { label, keywords: 'theme appearance', run: () => theme.set(mode) };
      if (m(c)) out.push({ ...c, group: 'Theme' });
    }
    return out;
  });
  const groups = $derived([...new Set(items.map((i) => i.group))]);

  function run(i: Item | undefined) {
    if (!i) return;
    open = false;
    i.run();
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      active = Math.min(items.length - 1, active + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      active = Math.max(0, active - 1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      run(items[active]);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      open = false;
    } else if (e.key === 'Tab') e.preventDefault();
  }
  $effect(() => {
    void q;
    active = 0;
  });
  $effect(() => {
    document.getElementById(`cp-${uid}-${active}`)?.scrollIntoView({ block: 'nearest' });
  });
</script>

{#if open}
  <div class="u-scrim" aria-hidden="true" onclick={() => (open = false)}></div>
  <div role="dialog" aria-modal="true" aria-label="Command palette" class="palette fixed left-1/2 top-[15vh] z-[51] w-[min(560px,calc(100vw-32px))] -translate-x-1/2 overflow-hidden rounded-[10px] border border-line bg-surface shadow-[var(--shadow-3)]">
    <div class="flex h-11 items-center gap-2 border-b border-line px-3">
      <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true" class="text-ink-3"><circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.5" /><path d="m10.5 10.5 3 3" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg>
      <input
        bind:this={inputEl}
        bind:value={q}
        class="h-full flex-1 bg-transparent text-[15px] outline-none placeholder:text-ink-3"
        placeholder="Search commands, graphs and examples"
        role="combobox"
        aria-label="Search commands"
        aria-expanded="true"
        aria-controls="cp-{uid}-list"
        aria-autocomplete="list"
        aria-activedescendant={items.length ? `cp-${uid}-${active}` : undefined}
        {onkeydown}
      />
      <Kbd>Esc</Kbd>
    </div>
    <div id="cp-{uid}-list" role="listbox" aria-label="Commands" class="max-h-[50vh] overflow-y-auto p-1">
      {#if items.length === 0}
        <p class="px-3 py-6 text-center text-sm text-ink-2">No command matches "{q}". Try "history" or "share".</p>
      {/if}
      {#each groups as g (g)}
        <div role="group" aria-labelledby="cp-{uid}-g-{g}">
          <p id="cp-{uid}-g-{g}" role="presentation" class="px-3 pb-1 pt-2 text-2xs font-semibold uppercase tracking-[.06em] text-ink-3">{g}</p>
          {#each items as it, i (i)}
            {#if it.group === g}
              <div
                id="cp-{uid}-{i}"
                role="option"
                tabindex="-1"
                aria-selected={i === active}
                class="flex h-9 cursor-pointer items-center justify-between rounded-md px-3 text-sm {i === active ? 'bg-accent-soft text-accent-ink' : 'text-ink'}"
                onpointermove={() => (active = i)}
                onclick={() => run(it)}
                onkeydown={() => {}}
              >
                <span class="truncate">{it.label}</span>
                {#if it.hint}<Kbd>{it.hint}</Kbd>{/if}
              </div>
            {/if}
          {/each}
        </div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .palette {
    animation: in 160ms var(--ease-out-quick);
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translate(-50%, -6px);
    }
  }
</style>
