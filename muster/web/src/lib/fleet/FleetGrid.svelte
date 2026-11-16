<script lang="ts" module>
  import type { Schemas } from '../api/client';
  export interface Section {
    id: string;
    name: string;
    total: number;
    tally: Schemas['Client']['tally'] | null;
    tiles: Schemas['DeviceTile'][];
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import { plural } from '../format';
  import { pageKeysBlocked } from '../keys';
  import { prefs } from '../stores/prefs.svelte';
  import Icon from '../components/Icon.svelte';
  import FleetTile from './FleetTile.svelte';

  let {
    sections,
    total,
    selected,
    hoverCardId,
    onopen,
    ontoggle,
    onclearselection,
    onhover,
    onunhover,
    onkeyfocus
  }: {
    sections: Section[];
    total: number;
    selected: Set<string>;
    /** id of the hover card element when visible (tile aria-describedby) */
    hoverCardId: { device: string; id: string } | null;
    onopen: (id: string, el: HTMLElement) => void;
    ontoggle: (id: string) => void;
    onclearselection: () => void;
    onhover: (id: string, el: HTMLElement) => void;
    onunhover: () => void;
    onkeyfocus: (id: string, el: HTMLElement) => void;
  } = $props();

  const SIZES = { compact: 14, comfortable: 22, large: 30 } as const;
  const GAP = 4;
  let widths = $state<Record<string, number>>({});
  let collapsed = $state<Record<string, boolean>>({});
  let focusId = $state<string | null>(null);
  let gridEl: HTMLDivElement | null = $state(null);

  const tile = $derived(SIZES[prefs.density]);
  const layout = $derived.by(() => {
    let rowIndex = 1;
    return sections.map((s) => {
      const w = widths[s.id] ?? 360;
      const cols = Math.max(1, Math.floor((w + GAP) / (tile + GAP)));
      const rows: Schemas['DeviceTile'][][] = [];
      if (!collapsed[s.id]) for (let i = 0; i < s.tiles.length; i += cols) rows.push(s.tiles.slice(i, i + cols));
      const headIndex = rowIndex++;
      const start = rowIndex;
      rowIndex += rows.length;
      return { s, cols, rows, headIndex, start };
    });
  });
  const rowCount = $derived(layout.reduce((n, l) => n + 1 + l.rows.length, 0));
  const colCount = $derived(layout.reduce((n, l) => Math.max(n, l.cols), 1));

  /** flat navigation order of visible tiles */
  const visible = $derived(layout.flatMap((l) => (collapsed[l.s.id] ? [] : l.s.tiles)));
  // keep a valid roving tab stop
  $effect(() => {
    if (!visible.length) focusId = null;
    else if (!focusId || !visible.some((d) => d.id === focusId)) focusId = visible[0].id;
  });

  function locate(id: string) {
    for (let si = 0; si < layout.length; si++) {
      const l = layout[si];
      const i = l.s.tiles.findIndex((d) => d.id === id);
      if (i >= 0 && !collapsed[l.s.id]) return { si, i, r: Math.floor(i / l.cols), c: i % l.cols };
    }
    return null;
  }
  function openSections() {
    return layout.map((l, si) => ({ l, si })).filter(({ l }) => !collapsed[l.s.id] && l.s.tiles.length);
  }
  async function moveTo(id: string | undefined) {
    if (!id) return;
    focusId = id;
    await tick();
    gridEl?.querySelector<HTMLElement>(`[data-id="${id}"]`)?.focus();
  }

  function key(e: KeyboardEvent) {
    if (!focusId) return;
    const pos = locate(focusId);
    if (!pos) return;
    const l = layout[pos.si];
    const tiles = l.s.tiles;
    const open = openSections();
    const oi = open.findIndex((o) => o.si === pos.si);
    let target: string | undefined;
    const atCol = (sec: (typeof layout)[number], r: number, c: number) => {
      const row = sec.rows[r];
      return row ? row[Math.min(c, row.length - 1)]?.id : undefined;
    };
    switch (e.key) {
      case 'ArrowRight':
        if (pos.c < l.cols - 1) target = tiles[pos.i + 1]?.id;
        break;
      case 'ArrowLeft':
        if (pos.c > 0) target = tiles[pos.i - 1]?.id;
        break;
      case 'ArrowDown':
        target = atCol(l, pos.r + 1, pos.c) ?? (open[oi + 1] ? atCol(open[oi + 1].l, 0, pos.c) : undefined);
        break;
      case 'ArrowUp':
        if (pos.r > 0) target = atCol(l, pos.r - 1, pos.c);
        else if (open[oi - 1]) target = atCol(open[oi - 1].l, open[oi - 1].l.rows.length - 1, pos.c);
        break;
      case 'Home':
        target = e.ctrlKey || e.metaKey ? visible[0]?.id : tiles[0]?.id;
        break;
      case 'End':
        target = e.ctrlKey || e.metaKey ? visible.at(-1)?.id : tiles.at(-1)?.id;
        break;
      case 'PageDown':
        target = open[oi + 1]?.l.s.tiles[0]?.id;
        break;
      case 'PageUp':
        target = open[oi - 1]?.l.s.tiles[0]?.id;
        break;
      case 'Enter':
      case ' ': {
        e.preventDefault();
        const el = gridEl?.querySelector<HTMLElement>(`[data-id="${focusId}"]`);
        if (el) onopen(focusId, el);
        return;
      }
      default:
        if (pageKeysBlocked(e)) return;
        if (e.key === 'x') {
          ontoggle(focusId);
        } else if (e.key === 'a') {
          const vi = visible.findIndex((d) => d.id === focusId);
          const rot = [...visible.slice(vi + 1), ...visible.slice(0, vi + 1)];
          target = rot.find((d) => d.open_alert_count > 0)?.id;
          if (!target) return;
        } else if (e.key === 'Escape') {
          if (!selected.size) return;
          onclearselection();
        } else return;
    }
    e.preventDefault();
    if (target) void moveTo(target);
  }

  function sectionLabel(s: Section) {
    const crit = s.tally?.critical_alerts ?? 0;
    return `${s.name}, ${plural(s.total, 'device')}${crit ? `, ${crit} critical` : ''}`;
  }
</script>

<div
  bind:this={gridEl}
  class="grid"
  role="grid"
  aria-label="Fleet health, {plural(total, 'device')}"
  aria-rowcount={rowCount}
  aria-colcount={colCount}
  aria-multiselectable="true"
  tabindex="-1"
  onkeydown={key}
  style="--tile: {tile}px"
>
  {#each layout as l (l.s.id)}
    {@const s = l.s}
    <div class="section" role="rowgroup" aria-label={sectionLabel(s)} bind:clientWidth={null, (w) => (widths[s.id] = w ?? 0)}>
      <div role="row" class="head" aria-rowindex={l.headIndex}>
        <div role="columnheader" aria-colspan={l.cols} class="hcell">
          <button
            type="button"
            class="collapse"
            aria-expanded={!collapsed[s.id]}
            aria-label="{collapsed[s.id] ? 'Expand' : 'Collapse'} {s.name}"
            onclick={() => (collapsed[s.id] = !collapsed[s.id])}
          >
            <Icon name="chevron" size={12} class={collapsed[s.id] ? 'rot' : ''} />
          </button>
          <span class="name">{s.name}</span>
          <span class="count tabular">{s.tiles.length === s.total ? s.total : `${s.tiles.length} of ${s.total}`}</span>
          {#if s.tally}
            <span class="tally">
              {#if s.tally.critical_alerts}<span class="crit">{s.tally.critical_alerts} critical</span>{/if}
              {#if s.tally.offline}<span class="offl">{s.tally.offline} offline</span>{/if}
              {#if s.tally.degraded}<span class="warn">{s.tally.degraded} degraded</span>{/if}
            </span>
          {/if}
        </div>
      </div>
      {#each l.rows as row, r (r)}
        <div role="row" class="trow" aria-rowindex={l.start + r}>
          {#each row as d (d.id)}
            <FleetTile
              {d}
              focused={d.id === focusId}
              selected={selected.has(d.id)}
              describedby={hoverCardId?.device === d.id ? hoverCardId.id : undefined}
              {onopen}
              {ontoggle}
              {onhover}
              {onunhover}
              onfocusin={(id, el) => {
                focusId = id;
                onkeyfocus(id, el);
              }}
            />
          {/each}
        </div>
      {/each}
    </div>
  {/each}
</div>

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 360px), 1fr)); gap: 24px 28px; }
  .grid:focus { outline: none; }
  .section { min-width: 0; }
  .head { margin-bottom: 10px; }
  .hcell { display: flex; align-items: center; gap: 8px; height: 30px; border-bottom: 1px solid var(--line); }
  .collapse { all: unset; cursor: pointer; display: grid; place-items: center; width: 18px; height: 18px; color: var(--fg-subtle-text); border-radius: var(--radius-xs); margin-left: -4px; }
  .collapse:hover { color: var(--fg); background: var(--surface-2); }
  .collapse:focus-visible { outline: 2px solid var(--focus-ring); }
  .collapse :global(.rot) { transform: rotate(-90deg); }
  .name { font-weight: 600; white-space: nowrap; flex-shrink: 0; }
  .count { color: var(--fg-subtle-text); }
  .tally { margin-left: auto; display: flex; gap: 0; font-size: var(--text-xs); white-space: nowrap; min-width: 0; overflow: hidden; }
  .tally span + span::before { content: '·'; color: var(--fg-subtle-text); margin: 0 6px; }
  .crit { color: var(--crit-fg); font-weight: 500; }
  .offl { color: var(--fg-muted); }
  .warn { color: var(--warn-fg); }
  .trow { display: flex; gap: 4px; margin-bottom: 4px; }
</style>
