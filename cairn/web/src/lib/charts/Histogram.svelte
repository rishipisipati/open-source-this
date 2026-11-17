<script lang="ts">
  import type { Domain, Histogram } from '../api/types';
  import { DOMAIN_LABEL, DOMAINS, fmtTheta } from '../format';
  import { linear } from './scale';

  interface Props {
    hist: Histogram;
    bMin: number;
    bMax: number;
    onbrush: (lo: number, hi: number) => void;
  }
  let { hist, bMin, bMax, onbrush }: Props = $props();
  let width = $state(640);
  const H = 150;
  const M = { top: 8, right: 8, bottom: 22, left: 34 };
  /** Neutral-to-accent ramp, built from tokens. */
  const RAMP: Record<Domain, string> = {
    number_sense: 'color-mix(in oklab, var(--color-accent) 22%, var(--color-border-strong))',
    operations: 'color-mix(in oklab, var(--color-accent) 42%, var(--color-border-strong))',
    fractions: 'color-mix(in oklab, var(--color-accent) 62%, var(--color-border-strong))',
    measurement: 'color-mix(in oklab, var(--color-accent) 82%, var(--color-border-strong))',
    ratio: 'var(--color-accent)',
  };
  const totals = $derived(hist.bins.map((b) => DOMAINS.reduce((s, d) => s + b.by_domain[d], 0)));
  const maxCount = $derived(Math.max(1, ...totals));
  const x = $derived(linear(hist.min, hist.max, M.left, width - M.right));
  const y = $derived(linear(0, maxCount, H - M.bottom, M.top));
  const total = $derived(totals.reduce((a, b) => a + b, 0));
  const peak = $derived(hist.bins[totals.indexOf(maxCount)]);
  const summary = $derived(`Difficulty histogram of ${total} items in ${hist.bins.length} bins from b ${hist.min} to ${hist.max}. Most items near b ${peak ? fmtTheta((peak.lo + peak.hi) / 2) : '–'}. Drag across bars to filter by difficulty.`);

  let drag = $state<{ a: number; b: number } | null>(null);
  function toB(clientX: number, el: Element) {
    const r = el.getBoundingClientRect();
    const px = clientX - r.left;
    const v = hist.min + ((px - M.left) / (width - M.left - M.right)) * (hist.max - hist.min);
    return Math.max(hist.min, Math.min(hist.max, v));
  }
  function down(e: PointerEvent) {
    const el = e.currentTarget as SVGElement;
    el.setPointerCapture(e.pointerId);
    const v = toB(e.clientX, el);
    drag = { a: v, b: v };
  }
  function move(e: PointerEvent) {
    if (drag) drag = { a: drag.a, b: toB(e.clientX, e.currentTarget as Element) };
  }
  function up() {
    if (!drag) return;
    const w = hist.bin_width;
    let lo = Math.floor(Math.min(drag.a, drag.b) / w) * w;
    let hi = Math.ceil(Math.max(drag.a, drag.b) / w) * w;
    if (hi - lo < w) hi = lo + w;
    lo = Math.max(hist.min, lo);
    hi = Math.min(hist.max, hi);
    drag = null;
    onbrush(lo, hi);
  }
  const sel = $derived(drag ? { lo: Math.min(drag.a, drag.b), hi: Math.max(drag.a, drag.b) } : { lo: bMin, hi: bMax });
  const filtered = $derived(sel.lo > hist.min || sel.hi < hist.max);
  let showTable = $state(false);
</script>

<div bind:clientWidth={width} class="w-full">
  <svg {width} height={H} viewBox="0 0 {width} {H}" role="img" aria-label={summary} class="block touch-none select-none" onpointerdown={down} onpointermove={move} onpointerup={up} style="cursor: crosshair">
    {#each [0, Math.round(maxCount / 2), maxCount] as v (v)}
      <line x1={M.left} x2={width - M.right} y1={y(v)} y2={y(v)} class="stroke-chart-grid" />
      <text x={M.left - 6} y={y(v) + 4} text-anchor="end" class="fill-muted text-xs num">{v}</text>
    {/each}
    {#each hist.bins as b, i (i)}
      {@const bw = Math.max(1, x(b.hi) - x(b.lo) - 2)}
      {@const inSel = b.lo >= sel.lo - 1e-9 && b.hi <= sel.hi + 1e-9}
      {#each DOMAINS as d, di (d)}
        {@const below = DOMAINS.slice(0, di).reduce((s, dd) => s + b.by_domain[dd], 0)}
        {#if b.by_domain[d] > 0}
          <rect x={x(b.lo) + 1} y={y(below + b.by_domain[d])} width={bw} height={y(below) - y(below + b.by_domain[d])} style="fill: {RAMP[d]}" opacity={filtered && !inSel ? 0.3 : 1} />
        {/if}
      {/each}
    {/each}
    {#each [-3, -2, -1, 0, 1, 2, 3] as v (v)}
      <text x={x(v)} y={H - 6} text-anchor="middle" class="fill-muted font-mono text-xs">{v < 0 ? `−${-v}` : v}</text>
    {/each}
    {#if filtered}
      <rect x={x(sel.lo)} y={M.top} width={Math.max(1, x(sel.hi) - x(sel.lo))} height={H - M.top - M.bottom} fill="none" class="stroke-accent" stroke-width="1.5" stroke-dasharray="4 3" />
    {/if}
  </svg>
  <div class="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted">
    {#each DOMAINS as d (d)}<span class="inline-flex items-center gap-1.5"><span class="size-2.5 rounded-xs" style="background: {RAMP[d]}"></span>{DOMAIN_LABEL[d]}</span>{/each}
    <button type="button" class="link ml-auto text-xs" aria-expanded={showTable} onclick={() => (showTable = !showTable)}>{showTable ? 'Hide table' : 'Show as table'}</button>
  </div>
  {#if showTable}
    <div class="mt-2 max-h-64 overflow-y-auto">
      <table class="w-full text-xs">
        <caption class="sr-only">Items per difficulty bin and domain</caption>
        <thead class="sticky top-0 bg-surface text-muted"><tr><th scope="col" class="text-left">b range</th>{#each DOMAINS as d (d)}<th scope="col" class="text-right">{DOMAIN_LABEL[d]}</th>{/each}<th scope="col" class="text-right">Total</th></tr></thead>
        <tbody>
          {#each hist.bins as b, i (i)}
            <tr class="border-b border-border"><td class="font-mono">{fmtTheta(b.lo)} to {fmtTheta(b.hi)}</td>{#each DOMAINS as d (d)}<td class="text-right num">{b.by_domain[d]}</td>{/each}<td class="text-right num font-semibold">{totals[i]}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>
