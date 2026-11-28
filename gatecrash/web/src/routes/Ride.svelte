<script lang="ts">
  // Lazy route: the Ride screen (and three.js with it) loads only when a ride starts.
  import Spinner from '../lib/components/Spinner.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  let attempt = $state(0);
  const load = $derived(attempt >= 0 ? import('./ride/RideScreen.svelte') : Promise.reject(new Error('unreachable')));
</script>

{#await load}
  <div class="ride-sky grid h-screen place-items-center" aria-busy="true">
    <h1 class="sr-only">Ride</h1>
    <p class="hud flex items-center gap-2 px-4 py-3 font-medium"><Spinner /> Warming up the engine...</p>
  </div>
{:then m}
  <m.default />
{:catch}
  <div class="mx-auto max-w-lg px-6 py-16">
    <h1 class="mb-3 text-xl font-semibold">Ride</h1>
    <ErrorState message="Couldn't start the ride. The game didn't load. Try again." onretry={() => attempt++} />
  </div>
{/await}

<style>
  .ride-sky { background: linear-gradient(var(--scene-sky-top), var(--scene-sky-bottom)); }
</style>
