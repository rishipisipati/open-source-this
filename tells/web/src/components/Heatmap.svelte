<script lang="ts">
  // 7 x 24 grid (24 x 7 when narrow). One tab stop; arrows move; readout below.
  import type { Heatmap } from '../lib/protocol';
  import { WEEKDAYS, WEEKDAYS_SHORT, hour, num } from '../lib/format';
  import Table from './Table.svelte';
  let { data, label }: { data: Heatmap; label: string } = $props();
  let d = $state(0);
  let h = $state(21);
  let w = $state(960);
  const narrow = $derived(w < 560);
  const bin = (v: number) => (v === 0 ? 0 : Math.min(5, 1 + Math.floor((4.999 * v) / Math.max(1, data.max))));
  const cellText = (dd: number, hh: number) =>
    `${WEEKDAYS[dd]}, ${hour(hh)} to ${hour(hh + 1)}: ${num(data.cells[dd]?.[hh] ?? 0)} ${(data.cells[dd]?.[hh] ?? 0) === 1 ? 'action' : 'actions'}`;
  let grid: HTMLDivElement;
  function key(e: KeyboardEvent) {
    const moves: Record<string, [number, number]> = narrow
      ? { ArrowUp: [0, -1], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] }
      : { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
    const m = moves[e.key];
    if (e.key === 'Home') h = 0;
    else if (e.key === 'End') h = 23;
    else if (!m) return;
    else {
      d = Math.min(6, Math.max(0, d + m[0]));
      h = Math.min(23, Math.max(0, h + m[1]));
    }
    e.preventDefault();
    grid.querySelector<HTMLElement>(`[data-cell="${d}-${h}"]`)?.focus();
  }
  const peak = $derived.by(() => {
    let best = { d: 0, h: 0, v: -1 };
    data.cells.forEach((row, dd) => row.forEach((v, hh) => { if (v > best.v) best = { d: dd, h: hh, v }; }));
    return best;
  });
  $effect(() => {
    d = peak.d;
    h = peak.h;
  });
</script>

<div bind:clientWidth={w}>
  <div class="scroll-region">
    <div
      bind:this={grid}
      role="grid"
      aria-label={label}
      tabindex="-1"
      class={['heat', (narrow) && 'narrow']}
      onkeydown={key}
    >
      {#if narrow}
        <div role="row" class="contents">
          <span role="columnheader" class="corner"></span>
          {#each WEEKDAYS_SHORT as wd (wd)}<span role="columnheader" class="axis text-center">{wd.slice(0, 1)}<span class="sr-only">{wd}</span></span>{/each}
        </div>
        {#each Array.from({ length: 24 }, (_, i) => i) as hh (hh)}
          <div role="row" class="contents">
            <span role="rowheader" class="axis pr-1 text-right">{hh % 3 === 0 ? hour(hh) : ''}</span>
            {#each WEEKDAYS as _, dd (dd)}
              <span
                role="gridcell"
                tabindex={dd === d && hh === h ? 0 : -1}
                data-cell="{dd}-{hh}"
                aria-label={cellText(dd, hh)}
                class="cell h{bin(data.cells[dd]?.[hh] ?? 0)}"
                onfocus={() => { d = dd; h = hh; }}
              ></span>
            {/each}
          </div>
        {/each}
      {:else}
        <div role="row" class="contents">
          <span role="columnheader" class="corner"></span>
          {#each Array.from({ length: 24 }, (_, i) => i) as hh (hh)}<span role="columnheader" class="axis text-center">{hh % 3 === 0 ? hour(hh) : ''}</span>{/each}
        </div>
        {#each WEEKDAYS as wd, dd (wd)}
          <div role="row" class="contents">
            <span role="rowheader" class="axis pr-2">{WEEKDAYS_SHORT[dd]}</span>
            {#each Array.from({ length: 24 }, (_, i) => i) as hh (hh)}
              <span
                role="gridcell"
                tabindex={dd === d && hh === h ? 0 : -1}
                data-cell="{dd}-{hh}"
                aria-label={cellText(dd, hh)}
                class="cell h{bin(data.cells[dd]?.[hh] ?? 0)}"
                onfocus={() => { d = dd; h = hh; }}
              ></span>
            {/each}
          </div>
        {/each}
      {/if}
    </div>
  </div>
  <p class="mt-3 text-sm" aria-live="polite">{cellText(d, h)}</p>
  <div class="mt-2 flex items-center gap-2 text-xs text-muted" aria-hidden="true">
    Fewer {#each [1, 2, 3, 4, 5] as k (k)}<span class="key h{k}"></span>{/each} More
  </div>
  <details class="mt-3 text-sm">
    <summary class="text-muted">Show as table</summary>
    <div class="mt-2">
      <Table
        caption="{label}, by hour and weekday"
        head={['Hour', ...WEEKDAYS_SHORT]}
        rows={Array.from({ length: 24 }, (_, hh) => [`${hour(hh)} to ${hour(hh + 1)}`, ...WEEKDAYS.map((_, dd) => num(data.cells[dd]?.[hh] ?? 0))])}
        numeric={[1, 2, 3, 4, 5, 6, 7]}
      />
    </div>
  </details>
</div>

<style>
  .heat { display: grid; grid-template-columns: 2.5rem repeat(24, minmax(14px, 1fr)); gap: 2px; min-width: 520px; }
  .heat.narrow { grid-template-columns: 3.5rem repeat(7, 1fr); min-width: 0; }
  .cell { display: block; aspect-ratio: 1; border-radius: var(--radius-sm); min-height: 14px; }
  .narrow .cell { aspect-ratio: auto; height: 18px; }
  .cell:focus-visible { outline: 2px solid var(--color-accent); outline-offset: 1px; }
  .axis { font-size: var(--text-xs); color: var(--color-muted); white-space: nowrap; line-height: 1; align-self: center; }
  .key { display: inline-block; width: 14px; height: 14px; border-radius: var(--radius-sm); }
</style>
