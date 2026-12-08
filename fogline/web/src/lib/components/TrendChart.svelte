<script lang="ts">
  import { date, med } from '../format';
  import { niceAxis, path } from '../chart';
  import { navigate, href } from '../router.svelte';

  interface Point {
    match_id: number;
    started_at: string;
    value: number | null;
  }
  interface Props {
    id: string;
    title: string;
    unit?: string;
    points: Point[];
    median: number | null;
    color: string;
  }
  let { id, title, unit = '', points, median, color }: Props = $props();

  let W = $state(360);
  const H = 180;
  const L = 36;
  const R = 12;
  const T = 12;
  const B = 22;

  const valid = $derived(points.filter((p) => p.value !== null) as (Point & { value: number })[]);
  const axis = $derived.by(() => {
    let max = median ?? 0;
    for (const p of valid) if (p.value > max) max = p.value;
    return niceAxis(max * 1.1, 3);
  });
  const xs = (i: number) => (points.length <= 1 ? (L + W - R) / 2 : L + (i / (points.length - 1)) * (W - L - R));
  const ys = (v: number) => T + (1 - v / axis.top) * (H - T - B);
  const d = $derived(path(points.map((p, i) => [xs(i), p.value === null ? null : ys(p.value)])));

  const last = $derived(valid.length ? valid[valid.length - 1] : null);
  const first = $derived(valid.length ? valid[0] : null);
  const summary = $derived(
    first && last
      ? `${title} went from ${med(first.value)} to ${med(last.value)} over ${points.length} matches${median !== null ? `, median ${med(median)}` : ''}.`
      : `${title}: no data.`,
  );

  let active = $state<number | null>(null);
  let hover = $state<number | null>(null);
  const shown = $derived(hover ?? active);
  let spoken = $state('');

  function key(e: KeyboardEvent) {
    if (points.length === 0) return;
    let n = active ?? -1;
    if (e.key === 'ArrowRight') n = Math.min(points.length - 1, n + 1);
    else if (e.key === 'ArrowLeft') n = n < 0 ? points.length - 1 : Math.max(0, n - 1);
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = points.length - 1;
    else if (e.key === 'Enter' && active !== null) {
      navigate(`/matches/${points[active].match_id}`);
      return;
    } else return;
    e.preventDefault();
    active = n;
    const p = points[n];
    spoken = `${date(p.started_at)}, ${title} ${p.value === null ? 'no value' : med(p.value)}. Enter opens the match.`;
  }
  function nearest(e: PointerEvent) {
    const r = (e.currentTarget as Element).getBoundingClientRect();
    const lx = e.clientX - r.left;
    let best = 0;
    for (let i = 1; i < points.length; i++) if (Math.abs(xs(i) - lx) < Math.abs(xs(best) - lx)) best = i;
    hover = points.length ? best : null;
  }
</script>

<figure class="min-w-0 rounded-lg border border-line bg-surface p-4">
  <figcaption class="mb-2 flex items-baseline justify-between gap-2">
    <span class="font-semibold">{title}</span>
    {#if last}<span class="num text-sm text-muted">last <span class="font-semibold text-fg">{med(last.value)}</span>{unit ? ` ${unit}` : ''}</span>{/if}
  </figcaption>
  <!-- Spec: the chart is role="img" with a text summary, and arrows move between its points when focused. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    bind:clientWidth={W}
    class="relative rounded-md"
    role="img"
    aria-label={summary}
    tabindex="0"
    onkeydown={key}
    onblur={() => (active = null)}
  >
    <svg
      width={W}
      height={H}
      viewBox="0 0 {W} {H}"
      class="block cursor-pointer"
      aria-hidden="true"
      onpointermove={nearest}
      onpointerleave={() => (hover = null)}
      onclick={() => hover !== null && navigate(`/matches/${points[hover].match_id}`)}
    >
      {#each axis.ticks as v (v)}
        <line x1={L} x2={W - R} y1={ys(v)} y2={ys(v)} stroke="var(--chart-grid)" />
        <text x={L - 6} y={ys(v) + 4} text-anchor="end" font-size="11" class="num-mono fill-muted">{v}</text>
      {/each}
      <line x1={L} x2={W - R} y1={ys(0)} y2={ys(0)} stroke="var(--chart-grid)" />
      {#if median !== null}
        <line x1={L} x2={W - R} y1={ys(median)} y2={ys(median)} stroke="var(--chart-axis)" stroke-dasharray="4 4" />
      {/if}
      <path {d} fill="none" stroke={color} stroke-width="2" stroke-linejoin="round" />
      {#each points as p, i (p.match_id)}
        {#if p.value !== null}
          <circle cx={xs(i)} cy={ys(p.value)} r={shown === i ? 5 : 3} fill={shown === i ? color : 'var(--surface)'} stroke={color} stroke-width="1.5" />
        {/if}
      {/each}
      {#if points.length}
        <text x={L} y={H - 4} font-size="11" class="fill-muted">{date(points[0].started_at)}</text>
        <text x={W - R} y={H - 4} text-anchor="end" font-size="11" class="fill-muted">{date(points[points.length - 1].started_at)}</text>
      {/if}
    </svg>
    {#if shown !== null && points[shown]}
      {@const p = points[shown]}
      <div
        class="pointer-events-none absolute top-0 rounded-md border border-line bg-surface-3 px-2.5 py-1.5 text-xs shadow-2"
        style="left:{Math.min(Math.max(xs(shown) - 60, 0), W - 124)}px"
        aria-hidden="true"
      >
        <span class="text-muted">{date(p.started_at)}</span> <span class="num font-semibold">{p.value === null ? '–' : med(p.value)}</span>
      </div>
    {/if}
  </div>
  <p class="sr-only" aria-live="polite">{spoken}</p>
  <details class="mt-2 text-sm">
    <summary class="cursor-pointer text-muted hover:text-fg">Show data as a table</summary>
    <table class="mt-2 w-full text-xs" id="{id}-table">
      <caption class="sr-only">{title} per match</caption>
      <thead class="text-muted"><tr><th class="py-1 text-left">Date</th><th class="py-1 text-right">{title}</th></tr></thead>
      <tbody>
        {#each points as p (p.match_id)}
          <tr class="border-t border-line">
            <td class="py-1"><a class="text-accent hover:underline" href={href(`/matches/${p.match_id}`)}>{date(p.started_at)}</a></td>
            <td class="num py-1 text-right">{p.value === null ? '–' : med(p.value)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </details>
</figure>
