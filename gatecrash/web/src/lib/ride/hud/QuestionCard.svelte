<script lang="ts">
  import type { Presentation } from '../../api/types';
  import { DIFFICULTY } from '../../game/lanes';
  // Question card with the distance bar ("Gate in ... m"). Remaining metres come from the client timer.
  let { pres, visible, remaining, distance, reduced }: { pres: Presentation; visible: boolean; remaining: number; distance: number; reduced: boolean } = $props();
  const fill = $derived(distance > 0 ? Math.max(0, Math.min(1, 1 - remaining / distance)) : 0);
  const late = $derived(distance > 0 && remaining / distance < 0.25);
  const long = $derived(pres.stem.length > 140);
</script>

<section class="hud card overflow-hidden" class:shown={visible} class:still={reduced} aria-label="Question {pres.seq}">
  <div class="px-5 pt-3.5 pb-3">
    <div class="flex flex-wrap items-center gap-2">
      <span class="hud-label">Question {pres.seq}</span>
      {#if pres.topic}<span class="chip">{pres.topic}</span>{/if}
      <span class="chip">{DIFFICULTY[pres.difficulty_label] ?? pres.difficulty_label}</span>
    </div>
    <p class="stem mt-1.5 font-semibold text-hud-ink" class:long>{pres.stem}</p>
  </div>
  <div class="flex items-center gap-3 border-t border-hud-line bg-hud-strong px-5 py-2">
    <span class="hud-label">Gate in</span>
    <span class="hud-num w-16 text-base" class:text-warn-ink={late} class:text-hud-ink={!late}>{Math.ceil(remaining)} m</span>
    <div class="track relative h-2 flex-1 rounded-pill" class:late class:pulse={late && !reduced} role="progressbar" aria-label="Distance to gate" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(fill * 100)}>
      <div class="bar absolute inset-y-0 left-0 rounded-pill" style="width:{fill * 100}%"></div>
      <div class="thumb absolute top-1/2 size-4 -translate-x-1/2 -translate-y-1/2 rounded-full" style="left:{fill * 100}%"></div>
    </div>
    <span class="hud-label">Cruise {pres.speed_limit_kmh}</span>
  </div>
</section>

<style>
  .card { opacity: 0; transform: translateY(-6px); transition: opacity 200ms, transform 200ms var(--ease-out-quick); }
  .card.shown { opacity: 1; transform: none; }
  .card.still { transform: none; }
  .stem { font-size: 25px; line-height: 32px; text-wrap: balance; }
  .stem.long { font-size: 20px; line-height: 28px; }
  @media (max-width: 900px) { .stem { font-size: 20px; line-height: 27px; } .stem.long { font-size: 17px; line-height: 24px; } }
  .chip { border-radius: 999px; background: var(--u-hud-track); color: var(--u-hud-ink); padding: 2px 10px; font-size: 13px; font-weight: 500; }
  .track { background: var(--u-hud-track); }
  .bar { background: linear-gradient(90deg, var(--lane-a), var(--boost)); }
  .thumb { background: var(--u-hud-strong); border: 3px solid var(--u-accent); }
  .track.late .bar { background: linear-gradient(90deg, var(--lane-b), var(--lane-b)); }
  .pulse { animation: pulse 800ms ease-in-out infinite; }
  @keyframes pulse { 50% { box-shadow: 0 0 0 3px color-mix(in srgb, var(--lane-b) 45%, transparent); } }
</style>
