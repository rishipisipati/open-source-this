<script lang="ts">
  /** As-of timeline scrubber (flows F4): tick per transaction date, snapping handle, major labels. */
  import { addMonths, formatISO, parseDate } from '../engine/vesting';
  import { fmtDate } from '../format';

  interface Event {
    date: string;
    count: number;
    cumulativeCount: number;
    majorLabels: string[];
  }
  interface Props {
    events: Event[];
    first: string;
    today: string;
    value: string;
    oninput: (iso: string) => void;
    onsettle?: (iso: string) => void;
  }
  let { events, first, today, value, oninput, onsettle }: Props = $props();

  const day = (iso: string) => Math.round(Date.parse(iso + 'T00:00:00Z') / 86400000);
  const d0 = $derived(day(first));
  const d1 = $derived(Math.max(day(today), d0 + 1));
  const pos = (iso: string) => Math.min(1, Math.max(0, (day(iso) - d0) / (d1 - d0)));
  const dates = $derived([...new Set([first, ...events.map((e) => e.date), today])].filter((d) => d <= today).sort());

  let track: HTMLDivElement | undefined = $state();
  let width = $state(600);
  let dragging = false;

  function nearest(px: number): string {
    const t = px / Math.max(1, width);
    let best = dates[0] ?? first;
    let bd = Infinity;
    for (const d of dates) {
      const dd = Math.abs(pos(d) - t);
      if (dd < bd) {
        bd = dd;
        best = d;
      }
    }
    return best;
  }
  function inEffect(iso: string): number {
    let n = 0;
    for (const e of events) if (e.date <= iso) n = e.cumulativeCount;
    return n;
  }
  function move(e: PointerEvent) {
    if (!dragging || !track) return;
    const r = track.getBoundingClientRect();
    const d = nearest(e.clientX - r.left);
    if (d !== value) oninput(d);
  }
  function key(e: KeyboardEvent) {
    const i = dates.findIndex((d) => d >= value);
    let next = value;
    if (e.key === 'ArrowRight' && e.shiftKey) next = formatISO(addMonths(parseDate(value), 1));
    else if (e.key === 'ArrowLeft' && e.shiftKey) next = formatISO(addMonths(parseDate(value), -1));
    else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') next = dates.find((d) => d > value) ?? today;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') next = [...dates].reverse().find((d) => d < value) ?? first;
    else if (e.key === 'Home') next = first;
    else if (e.key === 'End') next = today;
    else return;
    void i;
    e.preventDefault();
    if (next < first) next = first;
    if (next > today) next = today;
    if (next !== value) {
      oninput(next);
      onsettle?.(next);
    }
  }

  // Cluster ticks closer than 6px into one tick with a count badge.
  const ticks = $derived.by(() => {
    const out: { x: number; count: number; label: string | null; date: string }[] = [];
    for (const e of events) {
      if (e.date > today) continue;
      const x = pos(e.date) * width;
      const last = out[out.length - 1];
      if (last && x - last.x < 6) {
        last.count += e.count;
        if (!last.label && e.majorLabels[0]) last.label = e.majorLabels[0];
      } else out.push({ x, count: e.count, label: e.majorLabels[0] ?? null, date: e.date });
    }
    return out;
  });
  const labelled = $derived.by(() => {
    let lastX = -Infinity;
    return ticks.filter((t) => {
      if (!t.label || t.x - lastX < 150) return false;
      lastX = t.x;
      return true;
    });
  });
</script>

<div class="relative pt-5 pb-1">
  <div
    bind:this={track}
    bind:clientWidth={width}
    class="relative h-7 cursor-pointer touch-none"
    role="presentation"
    onpointerdown={(e) => {
      dragging = true;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
      move(e);
    }}
    onpointermove={move}
    onpointerup={() => {
      if (dragging) onsettle?.(value);
      dragging = false;
    }}
  >
    <div class="absolute top-3 right-0 left-0 h-1 rounded-xs bg-surface-sunken shadow-[inset_0_0_0_1px_var(--color-border)]"></div>
    <div class="absolute top-3 left-0 h-1 rounded-xs bg-accent" style="width:{pos(value) * 100}%"></div>
    {#each ticks as t (t.date)}
      <span class="absolute top-[18px] w-px {t.date <= value ? 'bg-text-muted' : 'bg-border-strong'}" style="left:{t.x}px;height:{t.label ? 10 : 6}px" aria-hidden="true"></span>
      {#if t.count > 3}
        <span class="num absolute top-[29px] -translate-x-1/2 text-[9.5px] text-text-muted" style="left:{t.x}px" aria-hidden="true">{t.count}</span>
      {/if}
    {/each}
    {#each labelled as t (t.date)}
      <span class="absolute -top-4 max-w-40 -translate-x-1/2 truncate text-2xs text-text-muted" style="left:{Math.min(Math.max(t.x, 70), width - 70)}px" aria-hidden="true">{t.label}</span>
    {/each}
    <div
      role="slider"
      tabindex="0"
      aria-label="As-of date"
      aria-valuemin={d0}
      aria-valuemax={d1}
      aria-valuenow={day(value)}
      aria-valuetext="{fmtDate(value, true)} — {inEffect(value)} transactions in effect"
      class="thumb absolute top-[5px] -ml-1.5 h-[18px] w-3 rounded-[3px] border-[1.5px] border-accent bg-surface-raised shadow-md"
      style="left:{pos(value) * 100}%"
      onkeydown={key}
    ></div>
  </div>
  <div class="num mt-3 flex justify-between text-2xs text-text-muted" aria-hidden="true">
    <span>{fmtDate(first)}</span><span>Today</span>
  </div>
</div>

<style>
  .thumb::after {
    content: '';
    position: absolute;
    left: 50%;
    top: 3.5px;
    bottom: 3.5px;
    width: 1.5px;
    margin-left: -0.75px;
    background: var(--color-accent);
  }
  .thumb:focus-visible {
    box-shadow:
      0 0 0 3px var(--color-accent-soft),
      var(--shadow-md);
  }
</style>
