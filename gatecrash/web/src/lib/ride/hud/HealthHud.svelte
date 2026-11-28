<script lang="ts">
  import Pip from '../../game/Pip.svelte';
  // Health pips from the API's ride.health / ride.pips. <=5 one row; 6-10 two rows (ceil(n/2) on top).
  let { health, pips, reduced }: { health: number; pips: number; reduced: boolean } = $props();
  const rows = $derived.by(() => {
    const all = Array.from({ length: pips }, (_, i) => i);
    if (pips <= 5) return [all];
    const top = Math.ceil(pips / 2);
    return [all.slice(0, top), all.slice(top)];
  });
  const stateOf = (i: number) => (i >= health ? 'broken' : health === 1 ? 'low' : 'full');
</script>

<div class="hud px-4 py-3" role="img" aria-label="Health {health} of {pips}">
  <div class="hud-label">Health</div>
  <div class="mt-1.5 flex flex-col gap-1">
    {#each rows as row, r (r)}
      <div class="flex gap-1.5">
        {#each row as i (i)}
          <span class="pipwrap" class:cracked={i >= health && !reduced}><Pip state={stateOf(i)} pulse={stateOf(i) === 'low' && !reduced} /></span>
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .cracked { animation: crack 240ms ease-out 1; }
  @keyframes crack { 25% { transform: translateX(-2px) rotate(-6deg); } 75% { transform: translateX(2px) rotate(6deg); } }
</style>
