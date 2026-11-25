<script lang="ts">
  // Renders telestration shapes in the 1000 x 562 overlay space (stroke with a dark halo for legibility).
  import type { Shape } from '../api/types';
  let { shapes, selected = null }: { shapes: Shape[]; selected?: number | null } = $props();
  const COLOR: Record<string, string> = {
    white: 'var(--u-pitch-ball)', playhead: 'var(--u-playhead)', 'code-4': 'var(--u-code-4)', 'code-3': 'var(--u-code-3)', 'code-1': 'var(--u-code-1)', black: 'var(--u-code-ink)',
  };
  function pts(p: number[]): string {
    const out: string[] = [];
    for (let i = 0; i + 1 < p.length; i += 2) out.push(`${p[i]},${p[i + 1]}`);
    return out.join(' ');
  }
  function head(p: number[], w: number): string {
    const [x1 = 0, y1 = 0, x2 = 0, y2 = 0] = p;
    const a = Math.atan2(y2 - y1, x2 - x1);
    const L = 10 + w * 3;
    const l = { x: x2 - L * Math.cos(a - 0.45), y: y2 - L * Math.sin(a - 0.45) };
    const r = { x: x2 - L * Math.cos(a + 0.45), y: y2 - L * Math.sin(a + 0.45) };
    return `${x2},${y2} ${l.x},${l.y} ${r.x},${r.y}`;
  }
  function bbox(s: Shape) {
    const xs = s.points.filter((_, i) => i % 2 === 0);
    const ys = s.points.filter((_, i) => i % 2 === 1);
    return { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
  }
</script>

{#each shapes as s, i (i)}
  {@const c = COLOR[s.color] ?? 'var(--u-pitch-ball)'}
  {@const [x1 = 0, y1 = 0, x2 = 0, y2 = 0] = s.points}
  <g data-shape={i}>
    {#each ['halo', 'fill'] as layer (layer)}
      {@const stroke = layer === 'halo' ? 'rgb(var(--u-shadow-rgb) / .55)' : c}
      {@const sw = layer === 'halo' ? s.width + 2 : s.width}
      {#if s.type === 'line' || s.type === 'arrow'}
        <line {x1} {y1} {x2} {y2} {stroke} stroke-width={sw} stroke-linecap="round" />
        {#if s.type === 'arrow'}<polygon points={head(s.points, s.width)} fill={stroke} stroke={stroke} stroke-width={layer === 'halo' ? 2 : 0} />{/if}
      {:else if s.type === 'circle'}
        <ellipse cx={(x1 + x2) / 2} cy={(y1 + y2) / 2} rx={Math.abs(x2 - x1) / 2} ry={Math.abs(y2 - y1) / 2} fill="none" {stroke} stroke-width={sw} />
      {:else if s.type === 'pen'}
        <polyline points={pts(s.points)} fill="none" {stroke} stroke-width={sw} stroke-linecap="round" stroke-linejoin="round" />
      {:else if s.type === 'text'}
        <text x={x1} y={y1} fill={layer === 'halo' ? 'none' : c} stroke={layer === 'halo' ? stroke : 'none'} stroke-width={layer === 'halo' ? 4 : 0} font-size={18 + s.width * 3} font-weight="700" font-family="var(--font-sans)">{s.text ?? ''}</text>
      {/if}
    {/each}
    {#if selected === i}
      {@const b = bbox(s)}
      {#each [[b.x, b.y], [b.x + b.w, b.y], [b.x, b.y + b.h], [b.x + b.w, b.y + b.h]] as [hx, hy], k (k)}
        <rect x={(hx ?? 0) - 4} y={(hy ?? 0) - 4} width="8" height="8" fill="var(--u-accent)" />
      {/each}
    {/if}
  </g>
{/each}
