<script lang="ts">
  import { deltaText, runTime } from '../../game/speedrun';
  import type { Split } from '../../api/types';
  // Speedrun run timer (display estimate between server values), cleared progress with 5 split ticks,
  // +5 s penalty chip and the split delta chip (solid, glyph + signed text).
  let {
    ms,
    cleared,
    target,
    penalty,
    chip,
    last,
    reduced,
  }: { ms: number; cleared: number; target: number; penalty: number | null; chip: { split: Split; id: number } | null; last: Split | null; reduced: boolean } = $props();
  const per = $derived(Math.max(1, Math.ceil(target / 5)));
  const ticks = $derived([1, 2, 3, 4].map((k) => Math.min(1, (k * per) / Math.max(1, target))));
  const kind = (s: Split) => (s.pb_delta_ms == null ? 'none' : s.pb_delta_ms < 0 ? 'ahead' : 'behind');
</script>

<div class="flex items-start gap-2">
  <div class="hud relative w-[236px] px-4 py-2.5" data-testid="run-timer">
    <div class="hud-label">Time</div>
    <div class="hud-num text-[56px] leading-[56px] text-hud-ink tabular-nums" class:pen={penalty != null && !reduced}>{runTime(ms)}</div>
    <div class="mt-1 text-sm font-medium text-hud-ink">Cleared {cleared} of {target}</div>
    <div class="relative mt-1 h-1.5 rounded-pill bg-[var(--u-hud-track)]">
      <div class="absolute inset-y-0 left-0 rounded-pill bg-[var(--boost)]" style="width:{(cleared / Math.max(1, target)) * 100}%"></div>
      {#each ticks as t, i (i)}<span class="absolute -top-0.5 h-2.5 w-0.5 bg-hud-ink" style="left:{t * 100}%"></span>{/each}
    </div>
    {#if penalty != null}
      {#key penalty}<span class="penchip" class:still={reduced} data-testid="penalty-chip">+5 s</span>{/key}
    {/if}
  </div>
  {#if chip}
    {#key chip.id}
      <span class="dchip big {kind(chip.split)}" data-testid="split-chip">
        {chip.split.pb_delta_ms == null ? 'First run: setting your best' : deltaText(chip.split.pb_delta_ms)}
      </span>
    {/key}
  {:else if last}
    <span class="dchip {kind(last)}">Last split {last.pb_delta_ms == null ? 'set' : deltaText(last.pb_delta_ms).slice(2)}</span>
  {/if}
</div>

<style>
  .dchip { border-radius: 999px; padding: 4px 12px; font-weight: 700; font-size: 14px; box-shadow: var(--shadow-hud); white-space: nowrap; animation: chip-in 150ms ease-out; }
  .dchip.big { font-size: 20px; padding: 8px 16px; }
  .dchip.ahead { background: var(--delta-ahead); color: var(--delta-ahead-ink); }
  .dchip.behind { background: var(--delta-behind); color: var(--delta-behind-ink); }
  .dchip.none { background: var(--u-hud-strong); color: var(--u-hud-ink); }
  @keyframes chip-in { from { opacity: 0; } }
  .penchip {
    position: absolute; right: 12px; top: 8px; border-radius: 999px; padding: 2px 10px; font-weight: 700;
    background: var(--penalty); color: var(--scene-sign-ink); animation: float 700ms ease-out forwards;
  }
  .penchip.still { animation: none; opacity: 0; }
  @keyframes float { 0% { transform: translateY(0); opacity: 1; } 80% { opacity: 1; } 100% { transform: translateY(-28px); opacity: 0; } }
  .pen { animation: pen 300ms ease-out; }
  @keyframes pen { 50% { color: var(--penalty); } }
</style>
