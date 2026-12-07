<script lang="ts">
  import type { S } from '../api/client';
  import { readCell, cellClass, cellLabel } from '../cells';
  import { pct, sha7, dateTime, suiteShort } from '../format';
  import { router } from '../state/router.svelte';
  import { ui } from '../state/ui.svelte';

  let {
    matrix,
    changes,
    highlight = $bindable(null),
    stale = false,
  }: {
    matrix: S['Matrix'];
    changes: Map<number, S['PolicyChange']>;
    highlight?: number | null;
    stale?: boolean;
  } = $props();

  const mq = matchMedia('(max-width: 639.98px)');
  let phone = $state(mq.matches);
  $effect(() => {
    const on = () => (phone = mq.matches);
    mq.addEventListener('change', on);
    return () => mq.removeEventListener('change', on);
  });

  const N = $derived(phone ? 20 : 40);
  const runs = $derived(matrix.runs.slice(-N));
  const offset = $derived(matrix.runs.length - runs.length);
  const rows = $derived(matrix.rows);
  const ROW_H = $derived(phone ? 44 : 24);

  let scroller = $state<HTMLDivElement>();
  let scrollTop = $state(0);
  let viewH = $state(560);
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW_H) - 10));
  const end = $derived(Math.min(rows.length, Math.ceil((scrollTop + viewH) / ROW_H) + 10));
  // Cell views computed once per matrix/column count, not per scroll frame.
  const views = $derived(rows.map((r) => r.cells.slice(offset).map((c) => readCell(c))));
  const visible = $derived(rows.slice(start, end).map((row, k) => ({ row, i: start + k })));

  let fr = $state(0);
  let fc = $state(-1);
  let focused = $state(false);
  const activeId = $derived(rows.length ? `mx-${fr}-${fc}` : undefined);

  // Axis: first column where a broken-classified failure appears.
  const firstBroken = $derived.by(() => {
    let min = Infinity;
    for (const r of rows) {
      if (r.status !== 'broken') continue;
      const idx = r.cells.slice(offset).findIndex((c) => c.endsWith('x'));
      if (idx >= 0 && idx < min) min = idx;
    }
    return Number.isFinite(min) && min > 6 && min < N - 10 ? min : null;
  });

  function ensureVisible(i: number, center = false) {
    if (!scroller) return;
    const top = i * ROW_H;
    if (center) scroller.scrollTop = Math.max(0, top - viewH / 2 + ROW_H / 2);
    else if (top < scroller.scrollTop) scroller.scrollTop = top;
    else if (top + ROW_H > scroller.scrollTop + viewH) scroller.scrollTop = top + ROW_H - viewH;
    scrollTop = scroller.scrollTop;
  }

  $effect(() => {
    if (highlight == null) return;
    const i = rows.findIndex((r) => r.test_id === highlight);
    if (i >= 0) {
      fr = i;
      ensureVisible(i, true);
    }
  });

  function key(e: KeyboardEvent) {
    if (!rows.length) return;
    let r = fr;
    let c = fc;
    switch (e.key) {
      case 'ArrowDown':
        r++;
        break;
      case 'ArrowUp':
        r--;
        break;
      case 'ArrowRight':
        c++;
        break;
      case 'ArrowLeft':
        c--;
        break;
      case 'Home':
        c = -1;
        break;
      case 'End':
        c = N - 1;
        break;
      case 'PageDown':
        r += 10;
        break;
      case 'PageUp':
        r -= 10;
        break;
      case 'Enter':
        e.preventDefault();
        e.stopPropagation();
        if (fc < 0) router.navigate(`/tests/${rows[fr].test_id}`);
        else ui.openRun(runs[fc].id);
        return;
      case 'r':
        e.preventDefault();
        e.stopPropagation();
        router.navigate(`/tests/${rows[fr].test_id}`);
        return;
      default:
        return;
    }
    e.preventDefault();
    e.stopPropagation();
    fr = Math.max(0, Math.min(rows.length - 1, r));
    fc = Math.max(-1, Math.min(N - 1, c));
    ensureVisible(fr);
  }

  // One shared tooltip, positioned from event delegation.
  let tip = $state<{ x: number; y: number; lines: string[] } | null>(null);
  function over(e: PointerEvent) {
    const el = (e.target as HTMLElement).closest<HTMLElement>('[data-c]');
    if (!el) {
      tip = null;
      return;
    }
    const i = Number(el.dataset.r);
    const c = Number(el.dataset.c);
    const row = rows[i];
    const run = runs[c];
    if (!row || !run) return;
    const v = readCell(row.cells[offset + c] ?? '');
    tip = {
      x: Math.min(e.clientX + 12, innerWidth - 300),
      y: e.clientY + 14,
      lines: [
        `${row.suite} › ${row.name}`,
        `${sha7(run.sha)} · ${run.branch} · ${dateTime(run.started_at)}`,
        v.attempts.length
          ? `attempts: ${v.attempts.join(', ')}${v.quarantined ? ' (quarantined)' : ''}`
          : 'did not run',
      ],
    };
  }
  function cellClick(e: MouseEvent) {
    const el = (e.target as HTMLElement).closest<HTMLElement>('[data-c]');
    if (!el) return;
    fr = Number(el.dataset.r);
    fc = Number(el.dataset.c);
    ui.openRun(runs[fc].id);
  }
  function markerTone(ch: S['PolicyChange'] | undefined): string | null {
    if (!ch) return null;
    if (ch.risk_hidden_failures > 0) return 'broken';
    if (ch.change === 'in') return 'quarantined';
    if (ch.change === 'out') return 'skipped';
    return null;
  }
</script>

<div class="relative">
  <div
    bind:this={scroller}
    bind:clientHeight={viewH}
    class="scroller"
    class:stale
    style="--rowh:{ROW_H}px;--n:{Math.max(runs.length, 1)};--rows:{rows.length}"
    role="grid"
    tabindex="0"
    aria-label="Flake matrix: {rows.length} tests by last {runs.length} runs, worst first. Arrow keys move, Enter opens, r opens the test."
    aria-rowcount={rows.length}
    aria-colcount={N + 2}
    aria-activedescendant={focused ? activeId : undefined}
    onscroll={() => (scrollTop = scroller?.scrollTop ?? 0)}
    onkeydown={key}
    onfocus={() => (focused = true)}
    onblur={() => (focused = false)}
    onpointerover={over}
    onpointerleave={() => (tip = null)}
  >
    <div style="height:{rows.length * ROW_H}px;position:relative">
      {#each visible as { row, i } (row.test_id)}
        {@const ch = changes.get(row.test_id)}
        {@const tone = markerTone(ch)}
        {@const hidden = ch && ch.hidden_failure_run_ids.length ? new Set(ch.hidden_failure_run_ids) : null}
        <div
          role="row"
          aria-rowindex={i + 1}
          class="mrow"
          class:hl={highlight === row.test_id}
          class:frow={focused && fr === i}
          style="top:{i * ROW_H}px"
        >
          <span
            class="marker"
            class:on={tone != null}
            style={tone ? `background:var(--h-${tone})` : ''}
            aria-hidden="true"
          ></span>
          <div
            role="rowheader"
            id="mx-{i}--1"
            class="lbl"
            class:fcell={focused && fr === i && fc === -1}
            title="{row.suite} › {row.name}"
          >
            <a href="/tests/{row.test_id}" tabindex="-1" class="truncate">
              <span class="mono text-muted">{suiteShort(row.suite)}</span>
              <span class="text-text">{row.name}</span>
              {#if ch}<span class="sr-only">
                  , policy draft: {ch.risk_hidden_failures > 0
                    ? `risk, hides ${ch.risk_hidden_failures} real failures`
                    : ch.change === 'in'
                      ? 'would be quarantined'
                      : ch.change === 'out'
                        ? 'would be released'
                        : 'stays'}
                </span>{/if}
            </a>
            {#if phone}<span class="flip mono">
                {row.status === 'broken' ? 'broken' : pct(row.flip_rate)}
              </span>{/if}
          </div>
          <div class="cells" onclick={cellClick} role="presentation">
            {#each views[i] as v, c (c)}
              <span
                role="gridcell"
                id="mx-{i}-{c}"
                data-r={i}
                data-c={c}
                class={cellClass(v)}
                class:risk={hidden?.has(runs[c]?.id)}
                class:fcell={focused && fr === i && fc === c}
                aria-label="{row.suite} › {row.name}, run {sha7(runs[c]?.sha)}, {cellLabel(v)}"
              ></span>
            {/each}
          </div>
          {#if !phone}
            <div role="gridcell" class="flip mono" class:broken={row.status === 'broken'}>
              {row.status === 'broken' ? 'broken' : pct(row.flip_rate)}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  </div>
  <div class="axis mono" aria-hidden="true">
    <span>test</span>
    <span class="relative flex justify-between">
      <span>{runs.length} runs ago</span>
      {#if firstBroken != null}
        <span class="absolute -translate-x-1/2 tx-broken" style="left:{(firstBroken / N) * 100}%">
          {sha7(runs[firstBroken]?.sha)}
        </span>
      {/if}
      <span>latest · {sha7(runs[runs.length - 1]?.sha)}</span>
    </span>
    <span class="text-right max-sm:hidden">flip</span>
  </div>
  {#if tip}
    <div class="tip" style="left:{tip.x}px;top:{tip.y}px" aria-hidden="true">
      {#each tip.lines as l, k (k)}<div class={k === 0 ? 'font-medium text-text' : 'mono text-muted'}>
          {l}
        </div>{/each}
    </div>
  {/if}
</div>

<style>
  .scroller {
    position: relative;
    height: min(
      clamp(320px, calc(100dvh - 330px), calc(var(--rowh) * 40)),
      calc(var(--rowh) * var(--rows) + 4px)
    );
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0 6px;
    transition: opacity 0.12s var(--ease-out);
    outline: none;
    border-radius: 6px;
  }
  .scroller:focus-visible {
    box-shadow: inset 0 0 0 2px var(--h-focus);
  }
  .stale {
    opacity: 0.6;
  }
  .mrow {
    position: absolute;
    left: 0;
    right: 0;
    height: var(--rowh);
    display: grid;
    grid-template-columns: 4px 300px minmax(0, 1fr) 56px;
    align-items: center;
    column-gap: 10px;
    padding-right: 6px;
    border-radius: 5px;
  }
  .mrow:hover,
  .mrow.frow {
    background: var(--h-surface-2);
  }
  .mrow.hl {
    background: var(--h-accent-soft);
  }
  .marker {
    width: 2px;
    height: 70%;
    border-radius: 2px;
    transform: scaleY(0);
    transition: transform 0.12s var(--ease-out);
  }
  .marker.on {
    transform: scaleY(1);
  }
  .lbl {
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-size: 13px;
    border-radius: 3px;
  }
  .lbl a {
    display: block;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .lbl a .mono {
    font-size: 12px;
    margin-right: 6px;
  }
  .lbl a:hover .text-text {
    text-decoration: underline;
  }
  .cells {
    display: grid;
    grid-template-columns: repeat(var(--n), minmax(0, 1fr));
    gap: 2px;
    height: 15px;
    cursor: pointer;
  }
  .cells :global(.hc) {
    height: 15px;
  }
  .cells :global(.hc:hover) {
    outline: 1px solid var(--h-text);
    outline-offset: 1px;
  }
  .risk {
    outline: 1px solid var(--h-broken) !important;
    outline-offset: 0;
    box-shadow: 0 0 0 1px var(--h-surface);
  }
  .fcell {
    outline: 2px solid var(--h-focus) !important;
    outline-offset: 1px;
  }
  .flip {
    text-align: right;
    font-size: 12px;
    color: var(--s-muted);
  }
  .flip.broken {
    color: var(--s-broken);
  }
  .axis {
    display: grid;
    grid-template-columns: 300px minmax(0, 1fr) 56px;
    column-gap: 10px;
    padding: 8px 12px 10px 26px;
    font-size: 11px;
    color: var(--s-muted);
    border-top: 1px solid var(--h-border);
  }
  .tip {
    position: fixed;
    z-index: 60;
    max-width: 300px;
    padding: 6px 9px;
    font-size: 12px;
    line-height: 17px;
    background: var(--h-surface);
    border: 1px solid var(--h-border-strong);
    border-radius: 7px;
    box-shadow: var(--h-shadow-2);
    pointer-events: none;
  }
  @media (max-width: 1279.98px) {
    .mrow,
    .axis {
      grid-template-columns: 4px 200px minmax(0, 1fr) 48px;
    }
    .axis {
      grid-template-columns: 200px minmax(0, 1fr) 48px;
    }
  }
  @media (max-width: 639.98px) {
    .scroller {
      height: min(60dvh, calc(var(--rowh) * 14), calc(var(--rowh) * var(--rows) + 4px));
      padding: 0 4px;
    }
    .mrow {
      grid-template-columns: 4px minmax(0, 1fr);
      grid-template-rows: auto 15px;
      row-gap: 3px;
      align-content: center;
      column-gap: 6px;
    }
    .marker {
      grid-row: 1 / span 2;
      height: 80%;
    }
    .lbl {
      justify-content: space-between;
    }
    .cells {
      grid-column: 2;
    }
    .axis {
      grid-template-columns: minmax(0, 1fr);
      padding: 8px 12px 10px 20px;
    }
    .axis > span:first-child {
      display: none;
    }
  }
</style>
