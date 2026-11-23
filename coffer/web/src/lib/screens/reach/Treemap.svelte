<script lang="ts" module>
  import type { ReachTile } from '../../api/types';
  export interface TileDelta {
    reached_before: number;
    reached_after: number;
    reach_pct_after: number;
  }
  export const tileKey = (t: ReachTile): string => `${t.kind}:${t.folder_id}`;
</script>

<script lang="ts">
  import { layoutTiles, nearestInDirection, type Placed } from '../../treemap';
  import { num, reachBucket, labelName } from '../../format';
  import LabelPill from '../../components/ui/LabelPill.svelte';

  let {
    tiles,
    subjectName,
    selectedKey,
    dropKey,
    deltas,
    picked,
    onselect,
    ondrill,
    onmore,
    onpreview,
  }: {
    tiles: ReachTile[];
    subjectName: string;
    selectedKey: string | null;
    dropKey: string | null;
    deltas: Map<string, TileDelta>;
    picked: boolean;
    onselect: (t: ReachTile) => void;
    ondrill: (t: ReachTile) => void;
    onmore: (hidden: ReachTile[]) => void;
    onpreview: (t: ReachTile) => void;
  } = $props();

  let w = $state(0);
  let h = $state(0);
  const placed = $derived(layoutTiles<ReachTile>(tiles, (t) => t.file_count, w, h, { minW: 56, minH: 40, gap: 2 }));
  const keyOf = (p: Placed<ReachTile>) => (p.item ? tileKey(p.item) : 'more');
  let focusKey = $state<string | null>(null);
  const tabKey = $derived(placed.some((p) => keyOf(p) === focusKey) ? focusKey : placed[0] ? keyOf(placed[0]) : null);
  const els: Record<string, HTMLElement | null> = $state({});
  let gAt = 0;

  const BG: Record<string, string> = {
    none: 'bg-reach-none',
    '1': 'bg-reach-1',
    '2': 'bg-reach-2',
    '3': 'bg-reach-3',
    full: 'bg-reach-full',
  };

  function blockedText(t: ReachTile): string {
    if (!t.blocked_files) return '';
    const parts = t.blocked.map((b) => `${num(b.count)} files blocked by ${b.label ? `${labelName(b.label)} rule` : 'rule'}`);
    return parts.length ? parts.join(', ') : `${num(t.blocked_files)} files blocked by label rule`;
  }

  function aria(t: ReachTile, d: TileDelta | undefined): string {
    const name = t.kind === 'files_here' ? `Files in ${t.name}` : t.name;
    let s = `${name}, ${num(t.file_count)} files, ${subjectName} reaches ${t.reach_pct} percent`;
    if (t.blocked_files) s += `, ${num(t.blocked_files)} blocked by label rule`;
    if (d) s += `, preview: ${num(d.reached_after - d.reached_before)} more files, ${d.reach_pct_after} percent after`;
    return s;
  }

  function focusAt(i: number) {
    const p = placed[i];
    if (!p) return;
    const k = keyOf(p);
    focusKey = k;
    els[k]?.focus();
  }

  function onkeydown(e: KeyboardEvent, i: number) {
    const p = placed[i];
    if (!p) return;
    const dirs: Record<string, 'left' | 'right' | 'up' | 'down'> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' };
    const dir = dirs[e.key];
    if (dir) {
      e.preventDefault();
      focusAt(nearestInDirection(placed.map((x) => x.rect), i, dir));
      return;
    }
    if (e.key === 'Home') return (e.preventDefault(), focusAt(0));
    if (e.key === 'End') return (e.preventDefault(), focusAt(placed.length - 1));
    if (e.key === 'g' && !e.metaKey && !e.ctrlKey) {
      gAt = Date.now();
      return;
    }
    if (e.key === 'Enter' && !e.metaKey && !e.ctrlKey) {
      e.preventDefault();
      e.stopPropagation();
      const chord = Date.now() - gAt < 1000;
      gAt = 0;
      if (!p.item) return onmore(p.hidden);
      if (picked || chord) onpreview(p.item);
      else onselect(p.item);
      return;
    }
    if (e.key === '.' && p.item?.kind === 'folder') {
      e.preventDefault();
      e.stopPropagation();
      ondrill(p.item);
    }
  }

  export function focusFirst() {
    focusAt(Math.max(0, placed.findIndex((p) => keyOf(p) === tabKey)));
  }
</script>

<div class="relative h-full w-full" bind:clientWidth={w} bind:clientHeight={h}>
  <div role="grid" aria-label="Reach map: folders by file count" aria-rowcount={1} class="absolute inset-0">
    <div role="row" class="contents">
      {#each placed as p, i (keyOf(p))}
        {@const k = keyOf(p)}
        {@const r = p.rect}
        {@const t = p.item}
        {#if t}
          {@const d = deltas.get(t.folder_id)}
          {@const fullyBlocked = t.reached_files === 0 && t.blocked_files > 0 && t.blocked_files >= t.file_count}
          {@const bucket = reachBucket(t.reach_pct)}
          {@const lightInk = !fullyBlocked && (bucket === '3' || bucket === 'full')}
          {@const blockedShare = t.file_count ? t.blocked_files / t.file_count : 0}
          {@const deltaShare = d && t.file_count ? Math.max(0, d.reached_after - d.reached_before) / t.file_count : 0}
          {@const blockedPx = blockedShare > 0 && !fullyBlocked ? Math.max(6, blockedShare * r.h) : 0}
          {@const deltaPx = deltaShare > 0 ? Math.max(6, deltaShare * (r.h - blockedPx)) : 0}
          {@const showCount = r.h >= 58}
          {@const showPill = (t.label === 'confidential' || t.label === 'restricted') && r.w >= 150 && r.h >= 50}
          {@const showPct = r.w >= 64 && r.h >= 44}
          <div
            bind:this={els[k]}
            role="gridcell"
            data-tile-id={t.folder_id}
            data-tile-key={k}
            tabindex={k === tabKey ? 0 : -1}
            aria-selected={k === selectedKey}
            title={fullyBlocked ? blockedText(t) : undefined}
            class="group absolute cursor-pointer overflow-hidden rounded-sm transition-colors duration-(--duration-slow) ease-out select-none
              {fullyBlocked ? 'hatch-blocked text-blocked' : BG[bucket]}
              {lightInk ? 'text-(--c-reach-ink-light)' : fullyBlocked ? '' : 'text-(--c-reach-ink-dark)'}
              {k === dropKey ? 'outline-2 -outline-offset-2 outline-preview outline-dashed' : k === selectedKey ? 'outline-2 -outline-offset-2 outline-ink' : 'hover:outline-1 hover:-outline-offset-1 hover:outline-ink'}
              focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
            style="left:{r.x}px;top:{r.y}px;width:{r.w}px;height:{r.h}px"
            onfocus={() => (focusKey = k)}
            onclick={(e) => (e.altKey && t.kind === 'folder' ? ondrill(t) : onselect(t))}
            ondblclick={() => t.kind === 'folder' && ondrill(t)}
            onkeydown={(e) => onkeydown(e, i)}
          >
            {#if k === dropKey}<span class="absolute inset-0 bg-preview/5" aria-hidden="true"></span>{/if}
            {#if deltaPx}
              <span class="absolute inset-x-0 border-t-2 border-preview bg-preview/28" style="bottom:{blockedPx}px;height:{deltaPx}px" aria-hidden="true"></span>
            {/if}
            {#if blockedPx}
              <span class="hatch-blocked absolute inset-x-0 bottom-0" style="height:{blockedPx}px" title={blockedText(t)} aria-hidden="true"></span>
            {/if}
            {#if k === selectedKey}
              <span class="absolute top-0 right-0 size-0 border-t-10 border-l-10 border-t-ink border-l-transparent" aria-hidden="true"></span>
            {/if}
            <span class="sr-only">{aria(t, d)}</span>
            <div class="relative flex h-full flex-col px-2.5 pt-2 pb-1.5" aria-hidden="true">
              <div class="flex items-start justify-between gap-2">
                <div class="flex min-w-0 flex-col items-start gap-0.5">
                  <span class="max-w-full truncate text-sm leading-5 font-semibold {fullyBlocked ? 'rounded-xs bg-surface px-1' : ''}">
                    {t.kind === 'files_here' ? `Files in ${t.name}` : t.name}
                  </span>
                  {#if showCount}
                    <span class="font-mono text-2xs leading-4 font-medium opacity-85 tabular {fullyBlocked ? 'rounded-xs bg-surface px-1 text-ink opacity-100' : ''}">{num(t.file_count)} files</span>
                  {/if}
                </div>
                {#if showPill && t.label}<LabelPill label={t.label} />{/if}
              </div>
              {#if showPct}
                <span class="mt-auto self-end font-mono text-2xs font-semibold tabular
                  {blockedPx || fullyBlocked || deltaPx ? 'rounded-xs bg-surface px-1 text-ink' : ''}"
                  style={blockedPx && !deltaPx ? `margin-bottom:${Math.max(0, blockedPx - 18)}px` : undefined}
                >
                  {#if d}{t.reach_pct}→{d.reach_pct_after}%{:else if fullyBlocked}blocked{:else}{t.reach_pct}%{/if}
                </span>
              {/if}
            </div>
          </div>
        {:else}
          <div
            bind:this={els[k]}
            role="gridcell"
            tabindex={k === tabKey ? 0 : -1}
            class="absolute flex cursor-pointer flex-col justify-center rounded-sm border border-dashed border-line-strong bg-sunken p-2 text-xs text-muted hover:text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
            style="left:{r.x}px;top:{r.y}px;width:{r.w}px;height:{r.h}px"
            onfocus={() => (focusKey = k)}
            onclick={() => onmore(p.hidden)}
            onkeydown={(e) => onkeydown(e, i)}
          >
            <span class="font-semibold" aria-hidden="true">{p.hidden.length} more</span>
            <span class="sr-only">{p.hidden.length} more folders, {num(p.hidden.reduce((s, x) => s + x.file_count, 0))} files</span>
          </div>
        {/if}
      {/each}
    </div>
  </div>
</div>
