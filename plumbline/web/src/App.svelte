<script lang="ts">
  import { interceptLinks, router } from './lib/router.svelte';
  import { ui } from './lib/ui.svelte';
  import Toaster from './lib/components/Toaster.svelte';
  import Shell from './screens/Shell.svelte';
  import SignIn from './screens/SignIn.svelte';
  import Player from './screens/player/Player.svelte';

  const area = $derived(router.path.startsWith('/take') ? 'take' : router.path === '/signin' ? 'signin' : 'staff');
</script>

<svelte:document onclick={interceptLinks} />

{#if area === 'take'}
  <Player />
{:else if area === 'signin'}
  <SignIn />
{:else}
  <Shell />
{/if}

<Toaster />
<div class="sr-only" role="status" aria-live="polite" aria-atomic="true">{ui.message}</div>
<div class="sr-only" aria-live="assertive" aria-atomic="true">{ui.assertive}</div>
