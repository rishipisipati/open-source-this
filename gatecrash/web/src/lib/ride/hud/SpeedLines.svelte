<script lang="ts">
  // Blitz speed lines: 14 thin streaks radiating from the vanishing point, only in the outer 22% ring
  // (left/right/top bands; nothing in the central 56%), 8-18% of the viewport long, 280 ms lifetime.
  let w = $state(1280);
  let h = $state(800);
  const VX = 0.5;
  const VY = 0.42;
  const lines = Array.from({ length: 14 }, (_, i) => {
    const r = (n: number) => ((Math.sin(i * 12.9898 + n * 78.233) * 43758.5453) % 1 + 1) % 1;
    const band = i % 3; // 0 left, 1 right, 2 top
    const along = 0.05 + r(1) * 0.9;
    const depth = r(2) * 0.18;
    const [px, py] = band === 0 ? [depth, along * 0.8] : band === 1 ? [1 - depth, along * 0.8] : [0.08 + along * 0.84, depth];
    return { px, py, len: 0.08 + r(3) * 0.1, delay: Math.round(r(4) * 280) };
  });
  const geo = $derived(
    lines.map((l) => {
      const dx = l.px * w - VX * w;
      const dy = l.py * h - VY * h;
      const d = Math.hypot(dx, dy) || 1;
      const L = l.len * Math.max(w, h);
      return { x1: l.px * w - (dx / d) * L * 0.2, y1: l.py * h - (dy / d) * L * 0.2, x2: l.px * w + (dx / d) * L * 0.8, y2: l.py * h + (dy / d) * L * 0.8, delay: l.delay };
    }),
  );
</script>

<div class="pointer-events-none absolute inset-0" aria-hidden="true" bind:clientWidth={w} bind:clientHeight={h} data-testid="speedlines">
  <div class="vig absolute inset-0"></div>
  <svg width={w} height={h} class="absolute inset-0">
    <defs>
      <linearGradient id="sl-g" gradientUnits="objectBoundingBox"><stop offset="0" stop-color="var(--boost)" stop-opacity="0" /><stop offset="1" stop-color="var(--boost)" stop-opacity="0.55" /></linearGradient>
    </defs>
    {#each geo as g, i (i)}
      <line x1={g.x1} y1={g.y1} x2={g.x2} y2={g.y2} stroke="color-mix(in srgb, var(--boost) 55%, transparent)" stroke-width="2" stroke-linecap="round" style="animation-delay:{g.delay}ms" />
    {/each}
  </svg>
</div>

<style>
  line { opacity: 0; animation: streak 280ms linear infinite; }
  @keyframes streak { 0% { opacity: 0; } 30% { opacity: 1; } 100% { opacity: 0; } }
  .vig { background: radial-gradient(ellipse at 50% 45%, transparent 55%, color-mix(in srgb, var(--boost) 10%, transparent) 100%); }
</style>
