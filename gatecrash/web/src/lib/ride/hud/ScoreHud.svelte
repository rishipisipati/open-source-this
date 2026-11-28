<script lang="ts">
  import { Tween } from 'svelte/motion';
  import { int } from '../../format';
  // Score + streak exactly as the API reports them; count-up is display only.
  let { score, streak, pop, reduced }: { score: number; streak: number; pop: { points: number; early: number; id: number } | null; reduced: boolean } = $props();
  const shown = new Tween(0, { duration: 400 });
  $effect(() => {
    void shown.set(score, { duration: reduced ? 0 : 400 });
  });
</script>

<div class="hud relative flex flex-col items-end px-4 py-3">
  <div class="hud-label">Score</div>
  {#key pop?.id}
    <div class="hud-num text-[40px] leading-[44px] text-hud-ink" class:bump={pop && pop.points > 0 && !reduced} aria-live="off">{int(Math.round(shown.current))}</div>
  {/key}
  <span class="sr-only">Score {score}</span>
  {#key streak}
    <div class="streak mt-1 rounded-pill px-2.5 py-0.5 font-display text-sm font-semibold" class:zero={streak === 0} class:pop={!reduced}>
      {#if streak >= 5}Streak {streak} · ×1.5{:else}Streak {streak}{/if}
    </div>
  {/key}
  {#if pop && pop.points > 0}
    {#key pop.id}
      <div class="float pointer-events-none absolute top-full right-3 mt-1 flex flex-col items-end" class:still={reduced} aria-hidden="true">
        <span class="hud-num rounded-sm bg-hud-strong px-1.5 text-lg text-hud-ink">+{pop.points}</span>
        {#if pop.early > 0}<span class="rounded-sm bg-hud-strong px-1.5 text-xs font-semibold text-hud-ink">+{pop.early} early</span>{/if}
      </div>
    {/key}
  {/if}
</div>

<style>
  .streak { background: var(--lane-b); color: var(--lane-b-ink); transition: opacity 200ms; }
  .streak.zero { background: var(--u-hud-track); color: var(--u-hud-ink); }
  .pop { animation: pop 300ms var(--ease-pop); }
  .bump { animation: bump 260ms ease-out; }
  .float { animation: float 1200ms ease-out forwards; }
  .float.still { animation: fade 1200ms linear forwards; }
  @keyframes pop { from { transform: scale(0.8); } }
  @keyframes bump { 50% { transform: scale(1.08); } }
  @keyframes float { 0% { opacity: 0; transform: translateY(8px); } 15% { opacity: 1; } 70% { opacity: 1; } 100% { opacity: 0; transform: translateY(-16px); } }
  @keyframes fade { 0%, 70% { opacity: 1; } 100% { opacity: 0; } }
</style>
