<script lang="ts">
  /** Command palette (⌘K / Ctrl K) — components.md + jtbd-ia §2.3. */
  import { onMount, tick } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import CornerDownLeft from '@lucide/svelte/icons/corner-down-left';
  import LayoutDashboard from '@lucide/svelte/icons/layout-dashboard';
  import Table from '@lucide/svelte/icons/table';
  import List from '@lucide/svelte/icons/list';
  import Users from '@lucide/svelte/icons/users';
  import Layers from '@lucide/svelte/icons/layers';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import ChartColumnDecreasing from '@lucide/svelte/icons/chart-column-decreasing';
  import Settings from '@lucide/svelte/icons/settings';
  import Plus from '@lucide/svelte/icons/plus';
  import Upload from '@lucide/svelte/icons/upload';
  import Download from '@lucide/svelte/icons/download';
  import Moon from '@lucide/svelte/icons/moon';
  import Keyboard from '@lucide/svelte/icons/keyboard';
  import LogOut from '@lucide/svelte/icons/log-out';
  import CalendarClock from '@lucide/svelte/icons/calendar-clock';
  import Columns2 from '@lucide/svelte/icons/columns-2';
  import Building from '@lucide/svelte/icons/building-2';
  import User from '@lucide/svelte/icons/user';
  import { portal, trapFocus, holdInert } from './overlay';
  import { overlays, theme, toasts } from '../stores/ui.svelte';
  import { session } from '../stores/session.svelte';
  import { commands, fuzzy, type Command } from '../stores/commands.svelte';
  import { router, cpath } from '../router.svelte';
  import { api, unwrap, type Schemas } from '../api/client';
  import { parseMoney, fmtPrice } from '../format';
  import { TX_TYPES } from '../txtypes';

  let { onsignout, onexportledger }: { onsignout: () => void; onexportledger: () => void } = $props();

  let input: HTMLInputElement | undefined = $state();
  let q = $state(overlays.paletteInitial);
  let active = $state(0);
  let prompting = $state<Command | null>(null);
  let promptError = $state<string | null>(null);
  let stakeholders = $state<Schemas['Stakeholder'][]>([]);
  let scenarios = $state<Schemas['ScenarioSummary'][]>([]);
  let classes = $state<Schemas['ShareClass'][]>([]);

  const cid = $derived(session.company?.id ?? '');

  onMount(() => {
    const release = holdInert();
    void tick().then(() => input?.focus());
    if (cid) {
      void unwrap(api.GET('/companies/{companyId}/stakeholders', { params: { path: { companyId: cid }, query: { limit: 500 } } })).then((p) => (stakeholders = p.items), () => {});
      void unwrap(api.GET('/companies/{companyId}/scenarios', { params: { path: { companyId: cid } } })).then((p) => (scenarios = p.items), () => {});
      void unwrap(api.GET('/companies/{companyId}/share-classes', { params: { path: { companyId: cid } } })).then((p) => (classes = p.items), () => {});
    }
    return release;
  });

  const go = (sub: string) => () => void router.navigate(cpath(cid, sub));

  const base = $derived.by((): Command[] => {
    const out: Command[] = [];
    if (cid) {
      out.push(
        { id: 'go-overview', group: 'Jump to', label: 'Go to Overview', keywords: 'nav home', hint: 'G O', icon: LayoutDashboard, run: go('') },
        { id: 'go-captable', group: 'Jump to', label: 'Go to Cap table', keywords: 'nav', hint: 'G C', icon: Table, run: go('/captable') },
        { id: 'go-ledger', group: 'Jump to', label: 'Go to Ledger', keywords: 'nav transactions', hint: 'G L', icon: List, run: go('/ledger') },
        { id: 'go-stakeholders', group: 'Jump to', label: 'Go to Stakeholders', keywords: 'nav people', hint: 'G S', icon: Users, run: go('/stakeholders') },
        { id: 'go-classes', group: 'Jump to', label: 'Go to Share classes', keywords: 'nav preferred', hint: 'G K', icon: Layers, run: go('/classes') },
        { id: 'go-rounds', group: 'Jump to', label: 'Go to Rounds', keywords: 'nav round modeler scenarios', hint: 'G R', icon: SlidersHorizontal, run: go('/rounds') },
        { id: 'go-exit', group: 'Jump to', label: 'Go to Exit waterfall', keywords: 'nav sale', hint: 'G E', icon: ChartColumnDecreasing, run: go('/exit') },
        { id: 'go-settings', group: 'Jump to', label: 'Go to Settings', keywords: 'nav company', icon: Settings, run: go('/settings') },
      );
      for (const t of TX_TYPES) {
        out.push({ id: `tx-${t.type}`, group: 'Ledger', label: t.label, keywords: t.keywords, hint: String(t.accel), icon: Plus, run: go(`/ledger/new?type=${t.type}`) });
      }
      out.push(
        { id: 'import', group: 'Ledger', label: 'Import ledger CSV', keywords: 'upload', icon: Upload, run: go('/ledger/import') },
        { id: 'export-ledger', group: 'Ledger', label: 'Export ledger CSV', keywords: 'download', icon: Download, run: onexportledger },
        { id: 'new-stakeholder', group: 'Data', label: 'New stakeholder', keywords: 'add person', icon: Plus, run: go('/stakeholders/new') },
        { id: 'new-class', group: 'Data', label: 'New share class', keywords: 'preferred series', icon: Plus, run: go('/classes/new') },
        {
          id: 'new-scenario',
          group: 'Model',
          label: 'New round scenario',
          keywords: 'pro forma raise',
          icon: Plus,
          run: () => {
            void unwrap(api.POST('/companies/{companyId}/scenarios', { params: { path: { companyId: cid } }, body: {} })).then(
              (s) => router.navigate(cpath(cid, `/rounds/${s.id}`)),
              () => toasts.error('Couldn’t create a scenario. Try again.'),
            );
          },
        },
        { id: 'compare', group: 'Model', label: 'Compare scenarios…', keywords: 'diff', icon: Columns2, run: go('/rounds/compare') },
        {
          id: 'exit-at',
          group: 'Model',
          label: 'Model exit at…',
          keywords: 'sale acquisition',
          icon: ChartColumnDecreasing,
          prompt: {
            placeholder: 'Exit value, like 45m',
            run: (v) => {
              const r = parseMoney(v);
              if (!r.ok) return 'Enter an amount like 45m or 45,000,000.';
              void router.navigate(cpath(cid, `/exit?value=${r.value}`));
              return null;
            },
          },
        },
        {
          id: 'as-of',
          group: 'View',
          label: 'Set as-of date…',
          keywords: 'timeline history',
          icon: CalendarClock,
          prompt: {
            placeholder: 'Date, like 2025-12-31',
            run: (v) => {
              if (!/^\d{4}-\d{2}-\d{2}$/.test(v.trim())) return 'Enter a date like 2025-12-31.';
              void router.navigate(cpath(cid, `/captable?asOf=${v.trim()}`));
              return null;
            },
          },
        },
      );
    }
    out.push(
      { id: 'theme', group: 'View', label: `Toggle theme (now ${theme.label()})`, keywords: 'dark mode light', hint: 'T', icon: Moon, run: () => theme.cycle() },
      { id: 'shortcuts', group: 'View', label: 'Show keyboard shortcuts', keywords: 'help', hint: '?', icon: Keyboard, run: () => (overlays.shortcuts = true) },
      { id: 'companies', group: 'Navigate', label: 'Switch company…', keywords: 'org', icon: Building, run: () => (overlays.companySwitcher = true) },
      { id: 'signout', group: 'Account', label: 'Sign out', keywords: 'logout', icon: LogOut, run: onsignout },
    );
    return out;
  });

  const entities = $derived.by((): Command[] => {
    if (!cid) return [];
    return [
      ...stakeholders.map((s) => ({
        id: `sh-${s.id}`,
        group: 'Stakeholders',
        label: s.name,
        keywords: `${s.kind} ${s.email ?? ''}`,
        meta: s.kind.charAt(0).toUpperCase() + s.kind.slice(1),
        icon: User,
        run: () => void router.navigate(cpath(cid, `/stakeholders/${s.id}`)),
      })),
      ...classes.map((c) => ({ id: `cls-${c.id}`, group: 'Share classes', label: c.name, keywords: c.kind, meta: c.kind.replace('_', ' '), icon: Layers, run: () => void router.navigate(cpath(cid, `/classes/${c.id}`)) })),
      ...scenarios.map((s) => ({ id: `sc-${s.id}`, group: 'Scenarios', label: s.name, keywords: 'round scenario', meta: s.pricePerShare ? fmtPrice(s.pricePerShare) : undefined, icon: SlidersHorizontal, run: () => void router.navigate(cpath(cid, `/rounds/${s.id}`)) })),
    ];
  });

  const ORDER = ['Recent', 'This page', 'Jump to', 'Stakeholders', 'Share classes', 'Scenarios', 'Ledger', 'Data', 'Model', 'View', 'Navigate', 'Account'];

  const results = $derived.by(() => {
    const all = [...commands.page.map((c) => ({ ...c, group: 'This page' })), ...base, ...entities];
    const query = q.trim();
    let list: (Command & { idx: number[]; score: number })[];
    if (!query) {
      const recent = commands.recent.map((id) => all.find((c) => c.id === id)).filter((c): c is Command => !!c);
      list = [
        ...recent.map((c) => ({ ...c, group: 'Recent', idx: [], score: 0 })),
        ...all.filter((c) => c.group !== 'Stakeholders' && c.group !== 'Share classes' && c.group !== 'Scenarios').map((c) => ({ ...c, idx: [], score: 0 })),
      ];
    } else {
      list = [];
      for (const c of all) {
        const m = fuzzy(query, c.label);
        const k = m ? null : c.keywords ? fuzzy(query, c.keywords) : null;
        if (m) list.push({ ...c, idx: m.idx, score: m.score });
        else if (k) list.push({ ...c, idx: [], score: k.score - 3 });
      }
      list.sort((a, b) => b.score - a.score);
    }
    const groups = new Map<string, typeof list>();
    for (const c of list) groups.set(c.group, [...(groups.get(c.group) ?? []), c]);
    const ordered = [...groups.entries()].sort((a, b) => (ORDER.indexOf(a[0]) + 99) % 99 - ((ORDER.indexOf(b[0]) + 99) % 99));
    if (query) ordered.sort((a, b) => (b[1][0]?.score ?? 0) - (a[1][0]?.score ?? 0));
    return ordered.map(([g, items]) => ({ group: g, items: items.slice(0, query ? 8 : 12) }));
  });
  const flat = $derived(results.flatMap((g) => g.items));

  $effect(() => {
    void q;
    active = 0;
  });

  function run(c: Command) {
    if (c.prompt) {
      prompting = c;
      q = '';
      promptError = null;
      void tick().then(() => input?.focus());
      return;
    }
    commands.noteRecent(c.id);
    overlays.closePalette();
    c.run?.();
  }
  function submitPrompt() {
    if (!prompting?.prompt) return;
    const err = prompting.prompt.run(q);
    if (err) promptError = err;
    else {
      commands.noteRecent(prompting.id);
      overlays.closePalette();
    }
  }
  function onkey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (prompting) {
        prompting = null;
        q = '';
      } else overlays.closePalette();
    } else if (prompting) {
      if (e.key === 'Enter') {
        e.preventDefault();
        submitPrompt();
      }
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      active = Math.min(flat.length - 1, active + 1);
      scrollActive();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      active = Math.max(0, active - 1);
      scrollActive();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const c = flat[active];
      if (c) run(c);
    } else if (e.key === 'Tab') {
      e.preventDefault();
      // Tab cycles groups
      let i = 0;
      const starts = results.map((g) => {
        const s = i;
        i += g.items.length;
        return s;
      });
      const cur = starts.findLastIndex((s: number) => s <= active);
      const next = e.shiftKey ? (cur - 1 + starts.length) % starts.length : (cur + 1) % starts.length;
      active = starts[next] ?? 0;
      scrollActive();
    }
  }
  function scrollActive() {
    void tick().then(() => document.getElementById(`cmdk-opt-${active}`)?.scrollIntoView({ block: 'nearest' }));
  }
  function highlight(label: string, idx: number[]): { ch: string; on: boolean }[] {
    const set = new Set(idx);
    return [...label].map((ch, i) => ({ ch, on: set.has(i) }));
  }
</script>

<div use:portal class="fixed inset-0 z-[55]" role="presentation">
  <div class="backdrop absolute inset-0" role="presentation" onclick={() => overlays.closePalette()}></div>
  <div
    use:trapFocus
    role="dialog"
    aria-modal="true"
    aria-label="Command palette"
    tabindex="-1"
    class="absolute top-[18vh] left-1/2 w-[min(600px,calc(100vw-2rem))] -translate-x-1/2 overflow-hidden rounded-lg border border-border bg-surface-raised shadow-lg"
    style="animation:pop-in var(--duration-base) var(--ease-out)"
  >
    <div class="flex h-[52px] items-center gap-2.5 border-b border-border px-4">
      <Search size={16} strokeWidth={1.6} class="text-text-muted" aria-hidden="true" />
      {#if prompting}<span class="tag shrink-0">{prompting.label.replace('…', '')}</span>{/if}
      <input
        bind:this={input}
        bind:value={q}
        class="h-full flex-1 bg-transparent text-md outline-none placeholder:text-text-muted"
        placeholder={prompting?.prompt?.placeholder ?? 'Search or run a command'}
        role="combobox"
        aria-expanded="true"
        aria-controls="cmdk-list"
        aria-autocomplete="list"
        aria-activedescendant={!prompting && flat[active] ? `cmdk-opt-${active}` : undefined}
        aria-label={prompting ? prompting.prompt?.placeholder : 'Search or run a command'}
        aria-describedby={promptError ? 'cmdk-err' : undefined}
        onkeydown={onkey}
      />
    </div>
    {#if prompting}
      <div class="px-4 py-3 text-sm text-text-muted">
        {#if promptError}<p id="cmdk-err" class="field-error mt-0">{promptError}</p>{:else}Press <kbd class="kbd">↵</kbd> to continue, <kbd class="kbd">esc</kbd> to go back.{/if}
      </div>
    {:else}
      <div id="cmdk-list" role="listbox" aria-label="Commands" class="max-h-[400px] overflow-y-auto py-1">
        {#each results as g (g.group)}
          {@const offset = flat.indexOf(g.items[0] as (typeof flat)[number])}
          <div role="group" aria-labelledby="cmdk-g-{g.group.replace(/\s/g, '')}">
            <p id="cmdk-g-{g.group.replace(/\s/g, '')}" class="caps-label px-4 pt-2.5 pb-1" role="presentation">{g.group}</p>
            {#each g.items as c, j (c.group + c.id)}
              {@const i = offset + j}
              <div
                id="cmdk-opt-{i}"
                role="option"
                aria-selected={i === active}
                tabindex="-1"
                class="opt relative flex h-9 cursor-pointer items-center gap-2.5 px-4 text-sm {i === active ? 'is-active' : ''}"
                onmousedown={(e) => {
                  e.preventDefault();
                  run(c);
                }}
                onmousemove={() => (active = i)}
              >
                {#if c.icon}<c.icon size={16} strokeWidth={1.6} />{/if}
                <span class="truncate">{#each highlight(c.label, c.idx) as h, k (k)}{#if h.on}<b class="font-semibold">{h.ch}</b>{:else}{h.ch}{/if}{/each}</span>
                {#if c.meta}<span class="num ml-auto text-xs text-text-muted">{c.meta}</span>{/if}
                {#if c.hint}<kbd class="kbd {c.meta ? '' : 'ml-auto'}">{c.hint}</kbd>{/if}
              </div>
            {/each}
          </div>
        {:else}
          <p class="px-4 py-6 text-center text-sm text-text-muted">No matches for “{q}”. Try a stakeholder name or a page.</p>
        {/each}
      </div>
    {/if}
    <div class="flex h-7 items-center gap-3 border-t border-border px-4 text-2xs text-text-muted" aria-hidden="true">
      <span>↑↓ navigate</span><span class="inline-flex items-center gap-1"><CornerDownLeft size={11} /> open</span><span>tab groups</span><span>esc close</span>
    </div>
  </div>
</div>

<style>
  .opt :global(svg) {
    color: var(--color-text-muted);
  }
  .opt.is-active {
    background: var(--color-accent-soft);
    box-shadow: inset 2px 0 0 var(--color-accent);
  }
</style>
