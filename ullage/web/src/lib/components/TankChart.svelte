<script lang="ts">
  import type { TankDetail } from '../api/types';
  import { dayHm, gal, hm, int } from '../format';

  let { tank, now }: { tank: TankDetail; now: string } = $props();

  const W = 440;
  const H = 150;
  const PAD = { l: 44, r: 8, t: 10, b: 20 };
  const pts = $derived([...tank.history, ...tank.projection].map((p) => ({ t: Date.parse(p.at), g: p.gallons })));
  const t0 = $derived(pts.length ? Math.min(...pts.map((p) => p.t)) : Date.parse(now) - 48 * 3600e3);
  const t1 = $derived(pts.length ? Math.max(...pts.map((p) => p.t)) : Date.parse(now) + 24 * 3600e3);
  const x = (t: number) => PAD.l + ((t - t0) / Math.max(t1 - t0, 1)) * (W - PAD.l - PAD.r);
  const y = (g: number) => PAD.t + (1 - g / Math.max(tank.capacity_gal, 1)) * (H - PAD.t - PAD.b);
  const path = (arr: { at: string; gallons: number }[]) =>
    arr.map((p, i) => `${i ? 'L' : 'M'}${x(Date.parse(p.at)).toFixed(1)},${y(p.gallons).toFixed(1)}`).join('');
  const hist = $derived(path(tank.history));
  const proj = $derived(
    tank.projection.length ? path([...(tank.history.length ? [tank.history[tank.history.length - 1]!] : []), ...tank.projection]) : '',
  );
  const nowX = $derived(x(Date.parse(now)));
  const rw = $derived(tank.reorder_window);
  const band = $derived.by(() => {
    const a = rw.opens_at ? Date.parse(rw.opens_at) : rw.open_now ? Date.parse(now) : null;
    if (a == null) return null;
    const b = rw.closes_at ? Date.parse(rw.closes_at) : t1;
    return { x: x(Math.max(a, t0)), w: Math.max(0, x(Math.min(b, t1)) - x(Math.max(a, t0))) };
  });
  const runX = $derived(tank.runout_at ? x(Date.parse(tank.runout_at)) : null);
  const ticks = $derived.by(() => {
    const out: number[] = [];
    const step = 12 * 3600e3;
    for (let t = Math.ceil(t0 / step) * step; t <= t1; t += step) out.push(t);
    return out;
  });
  const color = $derived(`var(--u-prod-${tank.product.code})`);
</script>

<figure class="m-0">
  <svg viewBox="0 0 {W} {H}" class="block w-full" role="img" aria-label="{tank.product.name} tank: 48 hour history and 24 hour projection. Data table follows.">
    {#if band}<rect x={band.x} y={PAD.t} width={band.w} height={H - PAD.t - PAD.b} fill="var(--u-warn-soft)" />{/if}
    {#each [0, 0.5, 1] as f (f)}
      <line x1={PAD.l} x2={W - PAD.r} y1={y(tank.capacity_gal * f)} y2={y(tank.capacity_gal * f)} stroke="var(--u-grid)" />
      <text x={PAD.l - 6} y={y(tank.capacity_gal * f) + 3} text-anchor="end" class="num" font-size="9" fill="var(--u-ink-3)">{int(Math.round(tank.capacity_gal * f))}</text>
    {/each}
    {#each ticks as t (t)}
      <text x={x(t)} y={H - 6} text-anchor="middle" class="num" font-size="9" fill="var(--u-ink-3)">{hm(new Date(t))}</text>
    {/each}
    <line x1={PAD.l} x2={W - PAD.r} y1={y(tank.safety_gal)} y2={y(tank.safety_gal)} stroke="var(--u-danger)" stroke-width="1" stroke-dasharray="4 3" />
    <text x={W - PAD.r} y={y(tank.safety_gal) - 3} text-anchor="end" font-size="9" fill="var(--u-danger)">safety</text>
    <path d={hist} fill="none" stroke={color} stroke-width="1.75" />
    {#if proj}<path d={proj} fill="none" stroke={color} stroke-width="1.75" stroke-dasharray="4 3" opacity=".75" />{/if}
    <line x1={nowX} x2={nowX} y1={PAD.t} y2={H - PAD.b} stroke="var(--u-accent)" stroke-width="1.5" />
    {#if runX != null}
      <line x1={runX} x2={runX} y1={PAD.t} y2={H - PAD.b} stroke="var(--u-danger)" stroke-width="1.5" />
      <text x={runX - 3} y={PAD.t + 9} text-anchor="end" font-size="9" fill="var(--u-danger)">runout {hm(tank.runout_at)}</text>
    {/if}
  </svg>
  <table class="sr-only">
    <caption>{tank.product.name} tank levels</caption>
    <thead><tr><th>Time</th><th>Gallons</th><th>Kind</th></tr></thead>
    <tbody>
      {#each tank.history as p (p.at)}<tr><td>{dayHm(p.at)}</td><td>{gal(p.gallons)}</td><td>reading</td></tr>{/each}
      {#each tank.projection as p (p.at)}<tr><td>{dayHm(p.at)}</td><td>{gal(p.gallons)}</td><td>projection</td></tr>{/each}
    </tbody>
  </table>
  <figcaption class="mt-1 flex flex-wrap gap-x-4 gap-y-1 text-2xs text-ink-3">
    <span>solid: readings</span><span>dashed: projection</span><span class="flex items-center gap-1"><i class="inline-block h-2 w-3 bg-warn-soft"></i>reorder window</span>
  </figcaption>
</figure>
