<script lang="ts">
  import { Tween } from 'svelte/motion';
  // 180-degree gauge: fills to speed/130, blue up to the limit, cyan boost zone beyond.
  let { kmh, limit, reduced }: { kmh: number; limit: number; reduced: boolean } = $props();
  const shown = new Tween(0, { duration: 300 });
  $effect(() => {
    void shown.set(kmh, { duration: reduced ? 0 : 300 });
  });
  const R = 34;
  const L = Math.PI * R;
  const frac = (v: number) => Math.max(0, Math.min(1, v / 130));
</script>

<div class="hud flex items-center gap-3 px-4 py-3">
  <svg width="84" height="48" viewBox="0 0 84 48" aria-hidden="true" class="arc">
    <path d="M8 44a34 34 0 0 1 68 0" fill="none" stroke="var(--u-hud-track)" stroke-width="8" stroke-linecap="round" />
    <path d="M8 44a34 34 0 0 1 68 0" fill="none" stroke="var(--boost)" stroke-width="8" stroke-linecap="round" stroke-dasharray="{frac(shown.current) * L} {L}" />
    <path d="M8 44a34 34 0 0 1 68 0" fill="none" stroke="var(--lane-a)" stroke-width="8" stroke-linecap="round" stroke-dasharray="{frac(Math.min(shown.current, limit)) * L} {L}" />
  </svg>
  <div>
    <div class="hud-num text-[48px] leading-[46px] text-hud-ink">{Math.round(shown.current)}</div>
    <div class="text-sm text-hud-ink-2">km/h · limit {limit}</div>
  </div>
</div>

<style>
  @media (max-width: 900px) { .arc { display: none; } }
</style>
