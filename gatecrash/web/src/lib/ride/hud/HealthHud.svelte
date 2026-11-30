<script lang="ts">
  import Pip from '../../game/Pip.svelte';
  // Health pips from the API's ride.health / ride.pips. <=5 one row; 6-10 two rows (ceil(n/2) on top).
  // v2: "streak to heal" dots (3, filled by the API's streak while a pip is missing) and the regen flip
  // when the API reports events.pip_restored (heal = event id).
  let { health, pips, streak, heal, reduced }: { health: number; pips: number; streak: number; heal: number | null; reduced: boolean } = $props();
  const rows = $derived.by(() => {
    const all = Array.from({ length: pips }, (_, i) => i);
    if (pips <= 5) return [all];
    const top = Math.ceil(pips / 2);
    return [all.slice(0, top), all.slice(top)];
  });
  const stateOf = (i: number) => (i >= health ? 'broken' : health === 1 ? 'low' : 'full');
  const dots = $derived(health < pips ? streak % 3 : 0);
</script>

<div class="hud px-4 py-3" role="img" aria-label="Health {health} of {pips}">
  <div class="hud-label">Health</div>
  <div class="mt-1.5 flex flex-col gap-1">
    {#each rows as row, r (r)}
      <div class="flex gap-1.5">
        {#each row as i (i)}
          {#key i === health - 1 ? heal : 0}
            <span class="pipwrap" class:cracked={i >= health && !reduced} class:healed={i === health - 1 && heal != null} class:still={reduced}><Pip state={stateOf(i)} pulse={stateOf(i) === 'low' && !reduced} /></span>
          {/key}
        {/each}
      </div>
    {/each}
  </div>
  {#if health < pips}
    <div class="mt-1.5 flex items-center gap-1" data-testid="heal-dots">
      {#each [0, 1, 2] as d (d)}<span class="dot" class:on={d < dots}></span>{/each}
      <span class="ml-1 text-[11px] font-medium text-hud-ink-2">streak to heal</span>
    </div>
  {/if}
</div>

<style>
  .cracked { animation: crack 240ms ease-out 1; }
  @keyframes crack { 25% { transform: translateX(-2px) rotate(-6deg); } 75% { transform: translateX(2px) rotate(6deg); } }
  .pipwrap { display: inline-block; }
  .healed { animation: flip 240ms ease-out 1, pulse 400ms 240ms ease-out 1; filter: drop-shadow(0 0 6px var(--success)); }
  .healed.still { animation: fadein 150ms linear 1; }
  @keyframes flip { from { transform: rotateY(90deg); } }
  @keyframes pulse { 50% { transform: scale(1.15); } }
  @keyframes fadein { from { opacity: 0.3; } }
  .dot { width: 8px; height: 8px; border-radius: 999px; border: 1.5px solid var(--success); }
  .dot.on { background: var(--success); }
</style>
