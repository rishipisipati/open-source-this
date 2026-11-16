<script lang="ts">
  let {
    values,
    color = 'cpu',
    threshold = null,
    label,
    width = 96,
    height = 24
  }: {
    values: (number | null)[];
    color?: 'cpu' | 'mem' | 'disk';
    threshold?: number | null;
    label: string;
    width?: number;
    height?: number;
  } = $props();

  const pad = 2;
  const geo = $derived.by(() => {
    const n = values.length;
    const x = (i: number) => (n <= 1 ? width - pad : pad + (i / (n - 1)) * (width - pad * 2));
    const y = (v: number) => pad + (1 - Math.min(100, Math.max(0, v)) / 100) * (height - pad * 2);
    const segs: { x: number; y: number }[][] = [];
    let cur: { x: number; y: number }[] = [];
    values.forEach((v, i) => {
      if (v === null || v === undefined) {
        if (cur.length) segs.push(cur);
        cur = [];
      } else cur.push({ x: x(i), y: y(v) });
    });
    if (cur.length) segs.push(cur);
    const line = segs.map((s) => s.map((p, i) => `${i ? 'L' : 'M'}${p.x.toFixed(1)},${p.y.toFixed(1)}`).join('')).join('');
    const area = segs
      .filter((s) => s.length > 1)
      .map((s) => `M${s[0].x.toFixed(1)},${height}` + s.map((p) => `L${p.x.toFixed(1)},${p.y.toFixed(1)}`).join('') + `L${s[s.length - 1].x.toFixed(1)},${height}Z`)
      .join('');
    const lastSeg = segs[segs.length - 1];
    const last = lastSeg?.[lastSeg.length - 1] ?? null;
    return { line, area, last, ty: threshold === null ? null : y(threshold) };
  });
</script>

<svg class="spark" {width} {height} viewBox="0 0 {width} {height}" role="img" aria-label={label} style="--c: var(--chart-{color})">
  {#if geo.ty !== null}
    <line x1="0" x2={width} y1={geo.ty} y2={geo.ty} class="thr" />
  {/if}
  {#if geo.area}<path d={geo.area} class="area" />{/if}
  {#if geo.line}<path d={geo.line} class="line" />{/if}
  {#if geo.last}<circle cx={geo.last.x} cy={geo.last.y} r="1.75" class="dot" />{/if}
</svg>

<style>
  .spark { display: block; overflow: visible; flex-shrink: 0; }
  .line { fill: none; stroke: var(--c); stroke-width: 1.5; stroke-linejoin: round; stroke-linecap: round; }
  .area { fill: var(--c); opacity: 0.12; }
  .dot { fill: var(--c); }
  .thr { stroke: var(--chart-threshold); stroke-width: 1; stroke-dasharray: 3 3; opacity: 0.6; }
</style>
