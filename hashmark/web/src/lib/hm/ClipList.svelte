<script lang="ts">
  // Ordered clip list: pointer drag on the handle (insertion line) or keyboard (Space pick up,
  // Up/Down move, Space drop, Esc cancel). onreorder gets the new id order; the server's reply wins.
  import { tick } from 'svelte';
  import type { PlaylistItem } from '../api/types';
  import { mmss, tc } from '../time';
  import Badge from '../components/Badge.svelte';
  import RowMenu from './RowMenu.svelte';
  import MiniPitch from './MiniPitch.svelte';

  let {
    items,
    current = null,
    playing = false,
    onselect,
    onreorder,
    ontrim,
    ontelestrate,
    onremove,
    announce,
  }: {
    items: PlaylistItem[];
    current?: number | null;
    playing?: boolean;
    onselect: (it: PlaylistItem) => void;
    onreorder: (ids: number[]) => void;
    ontrim: (it: PlaylistItem) => void;
    ontelestrate: (it: PlaylistItem) => void;
    onremove: (it: PlaylistItem) => void;
    announce: (m: string) => void;
  } = $props();

  let picked = $state<{ id: number; from: number; order: number[] } | null>(null);
  let drag = $state<{ id: number; insert: number } | null>(null);
  let listEl: HTMLOListElement | null = $state(null);
  const view = $derived.by(() => {
    if (!picked) return items;
    const byId = new Map(items.map((i) => [i.id, i]));
    return picked.order.map((id) => byId.get(id)).filter((x): x is PlaylistItem => Boolean(x));
  });

  async function focusHandle(id: number) {
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-handle="${id}"]`)?.focus();
  }
  function handleKey(e: KeyboardEvent, it: PlaylistItem) {
    const n = items.length;
    if (e.key === ' ' || e.key === 'Enter') {
      e.preventDefault();
      if (!picked) {
        const from = items.findIndex((x) => x.id === it.id);
        picked = { id: it.id, from, order: items.map((x) => x.id) };
        announce(`Picked up clip ${from + 1} of ${n}`);
      } else {
        const order = picked.order;
        const pos = order.indexOf(picked.id);
        const changed = pos !== picked.from;
        picked = null;
        announce(`Dropped at position ${pos + 1}`);
        if (changed) onreorder(order);
        void focusHandle(it.id);
      }
    } else if ((e.key === 'ArrowUp' || e.key === 'ArrowDown') && picked) {
      e.preventDefault();
      const order = [...picked.order];
      const i = order.indexOf(picked.id);
      const j = e.key === 'ArrowUp' ? i - 1 : i + 1;
      if (j < 0 || j >= order.length) return;
      [order[i], order[j]] = [order[j]!, order[i]!];
      picked = { ...picked, order };
      announce(`Moved to position ${j + 1} of ${n}`);
      void focusHandle(picked.id);
    } else if (e.key === 'Escape' && picked) {
      e.preventDefault();
      e.stopPropagation();
      picked = null;
      announce('Reorder cancelled');
      void focusHandle(it.id);
    }
  }
  function insertAt(y: number): number {
    const rows = Array.from(listEl?.querySelectorAll<HTMLElement>('[data-clip]') ?? []);
    for (let i = 0; i < rows.length; i++) {
      const r = rows[i]!.getBoundingClientRect();
      if (y < r.top + r.height / 2) return i;
    }
    return rows.length;
  }
  function pdown(e: PointerEvent, it: PlaylistItem) {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { id: it.id, insert: items.findIndex((x) => x.id === it.id) };
  }
  function pmove(e: PointerEvent) {
    if (drag) drag = { ...drag, insert: insertAt(e.clientY) };
  }
  function pup() {
    const d = drag;
    drag = null;
    if (!d) return;
    const ids = items.map((x) => x.id);
    const from = ids.indexOf(d.id);
    let to = d.insert;
    if (to > from) to -= 1;
    if (to === from) return;
    ids.splice(from, 1);
    ids.splice(to, 0, d.id);
    onreorder(ids);
    announce(`Dropped at position ${to + 1}`);
  }
</script>

<ol role="list" class="relative flex flex-col" bind:this={listEl} aria-label="Clips">
  {#each view as it, i (it.id)}
    <li
      role="listitem"
      data-clip={it.id}
      class="relative flex h-14 items-center gap-2 border-b border-line px-2 {current === it.id ? 'bg-accent-soft' : ''} {picked?.id === it.id || drag?.id === it.id ? 'bg-ghost' : ''}"
    >
      {#if drag && drag.insert === i}<span class="absolute inset-x-0 -top-px h-0.5 bg-accent" aria-hidden="true"></span>{/if}
      <button
        type="button"
        data-handle={it.id}
        class="u-btn u-btn-ghost h-8 w-6 cursor-grab touch-none"
        aria-roledescription="sortable"
        aria-label="Reorder {it.title}, position {i + 1} of {view.length}"
        aria-pressed={picked?.id === it.id}
        onkeydown={(e) => handleKey(e, it)}
        onpointerdown={(e) => pdown(e, it)}
        onpointermove={pmove}
        onpointerup={pup}
      >
        <svg width="10" height="14" viewBox="0 0 10 14" aria-hidden="true">{#each [2, 7, 12] as y (y)}<circle cx="2.5" cy={y} r="1.2" fill="currentColor" /><circle cx="7.5" cy={y} r="1.2" fill="currentColor" />{/each}</svg>
      </button>
      <span class="num w-5 text-right text-xs text-ink-3">{i + 1}</span>
      {#if it.match_kind === 'sim'}<MiniPitch />{:else}<span class="grid h-[40px] w-[72px] place-items-center rounded-xs bg-surface-3 text-2xs text-ink-3">Video</span>{/if}
      <button type="button" class="min-w-0 flex-1 text-left" onclick={() => onselect(it)}>
        <span class="block truncate font-medium">{it.title}</span>
        <span class="num block truncate text-xs text-ink-3">{it.match_name} · {tc(it.start_ms)} · {mmss(it.end_ms - it.start_ms)}</span>
      </button>
      {#if !it.footage_available}<Badge tone="danger">Footage missing</Badge>
      {:else if current === it.id && playing}<Badge tone="accent">Playing</Badge>
      {:else if it.telestration}<Badge>Drawing</Badge>{/if}
      <RowMenu label="Clip actions for {it.title}" items={[{ label: 'Trim', run: () => ontrim(it) }, { label: 'Telestrate', run: () => ontelestrate(it) }, { label: 'Remove', danger: true, run: () => onremove(it) }]} />
    </li>
  {/each}
  {#if drag && drag.insert === view.length}<li class="h-0.5 bg-accent" aria-hidden="true"></li>{/if}
</ol>
