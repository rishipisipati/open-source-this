<script lang="ts">
  import { Tween } from 'svelte/motion';
  // Compact 180-degree gauge (v2: 36 px numerals, 130 px arc): blue up to the limit, cyan boost beyond.
  let { kmh, limit, reduced }: { kmh: number; limit: number; reduced: boolean } = $props();
  const shown = new Tween(0, { duration: 300 });
  $effect(() => {
    void shown.set(kmh, { duration: reduced ? 0 : 300 });
  });
  const R = 26;
  const L = Math.PI * R;
  const frac = (v: number) => Math.max(0, Math.min(1, v / 200));
</script>

<div class="hud flex items-center gap-2.5 px-3 py-2">
  <svg width="64" height="36" viewBox="0 0 64 36" aria-hidden="true" class="arc">
    <path d="M6 33a26 26 0 0 1 52 0" fill="none" stroke="var(--u-hud-track)" stroke-width="6" stroke-linecap="round" />
    <path d="M6 33a26 26 0 0 1 52 0" fill="none" stroke="var(--boost)" stroke-width="6" stroke-linecap="round" stroke-dasharray="{frac(shown.current) * L} {L}" />
    <path d="M6 33a26 26 0 0 1 52 0" fill="none" stroke="var(--lane-a)" stroke-width="6" stroke-linecap="round" stroke-dasharray="{frac(Math.min(shown.current, limit)) * L} {L}" />
  </svg>
  <div>
    <div class="hud-num text-[36px] leading-[34px] text-hud-ink">{Math.round(shown.current)}</div>
    <div class="text-xs text-hud-ink-2">km/h · limit {limit}</div>
  </div>
</div>

<style>
  @media (max-width: 900px) { .arc { display: none; } }
</style>
