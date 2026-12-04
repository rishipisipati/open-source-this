<script lang="ts">
  // Half gauge for KR-20 over [0.5, 1.0] with zones <0.70 danger, 0.70–0.80 warning, >=0.80 success.
  let { value, target }: { value: number | null; target: number } = $props();
  const MIN = 0.5;
  const MAX = 1;
  const cx = 100;
  const cy = 92;
  const r = 78;
  const ang = (v: number) => Math.PI * (1 - (Math.max(MIN, Math.min(MAX, v)) - MIN) / (MAX - MIN));
  const pt = (v: number, rr = r) => [cx + rr * Math.cos(ang(v)), cy - rr * Math.sin(ang(v))] as const;
  function arc(a: number, b: number) {
    const [x1, y1] = pt(a);
    const [x2, y2] = pt(b);
    return `M ${x1.toFixed(2)} ${y1.toFixed(2)} A ${r} ${r} 0 0 1 ${x2.toFixed(2)} ${y2.toFixed(2)}`;
  }
  const needle = $derived(value === null ? null : pt(value, r - 22));
  const t1 = $derived(pt(target, r - 12));
  const t2 = $derived(pt(target, r + 12));
</script>

<svg viewBox="0 0 200 104" class="h-[104px] w-[200px]" aria-hidden="true">
  <path d={arc(0.5, 0.695)} stroke="var(--danger)" stroke-width="12" fill="none" />
  <path d={arc(0.705, 0.795)} stroke="var(--warning)" stroke-width="12" fill="none" />
  <path d={arc(0.805, 1)} stroke="var(--success)" stroke-width="12" fill="none" />
  <line x1={t1[0]} y1={t1[1]} x2={t2[0]} y2={t2[1]} stroke="var(--chart-target)" stroke-width="2.5" />
  {#if needle}
    <line x1={cx} y1={cy} x2={needle[0]} y2={needle[1]} stroke="var(--fg)" stroke-width="2.5" stroke-linecap="round" />
  {/if}
  <circle {cx} {cy} r="5" fill="var(--fg)" />
</svg>
