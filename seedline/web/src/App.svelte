<script lang="ts">
  import Sidebar from './lib/Sidebar.svelte';
  import ToastHost from './lib/components/ToastHost.svelte';
  import ShortcutSheet from './lib/ShortcutSheet.svelte';
  import CreatorDrawer from './lib/screens/CreatorDrawer.svelte';
  import ErrorState from './lib/components/ErrorState.svelte';
  import Skeleton from './lib/components/Skeleton.svelte';
  import SignIn from './lib/screens/SignIn.svelte';
  import Overview from './lib/screens/Overview.svelte';
  import Requests from './lib/screens/Requests.svelte';
  import Rules from './lib/screens/Rules.svelte';
  import Creators from './lib/screens/Creators.svelte';
  import Outreach from './lib/screens/Outreach.svelte';
  import { route, navigate } from './lib/stores/router.svelte';
  import { session, boot } from './lib/stores/session.svelte';
  import { ui } from './lib/stores/ui.svelte';
  import { chord, onGlobalKeydown, useKeys } from './lib/stores/keys.svelte';
  import { setUnauthorizedHandler } from './lib/api/client';

  setUnauthorizedHandler(() => {
    session.me = null;
    session.status = 'anonymous';
  });
  boot();

  $effect(() => {
    if (session.status === 'anonymous' && route.name !== 'sign-in') navigate('sign-in');
    if (session.status === 'ready' && route.name === 'sign-in') navigate('overview');
  });

  useKeys(() => ({
    '?': () => {
      ui.shortcutsOpen = true;
    },
  }));
</script>

<svelte:window onkeydown={onGlobalKeydown} />

{#if session.status === 'booting'}
  <div class="flex h-screen" aria-busy="true">
    <div class="w-(--layout-sidebar) border-r border-border bg-surface"></div>
    <main class="flex-1 p-8"><h1 class="sr-only">Loading Seedline</h1><Skeleton class="h-8 w-64" /></main>
  </div>
{:else if session.status === 'offline'}
  <main class="grid h-screen place-items-center">
    <h1 class="sr-only">Seedline</h1>
    <ErrorState message="Can't reach the Seedline API. Check that the server is running." onretry={boot} />
  </main>
{:else if session.status === 'anonymous' || route.name === 'sign-in'}
  <SignIn />
{:else}
  <div class="flex h-screen overflow-hidden">
    <Sidebar />
    <main class="flex min-w-0 flex-1 flex-col overflow-hidden" id="main">
      {#key route.name}
        {#if route.name === 'overview'}<Overview />
        {:else if route.name === 'requests'}<Requests />
        {:else if route.name === 'rules'}<Rules />
        {:else if route.name === 'creators'}<Creators />
        {:else if route.name === 'outreach'}<Outreach />
        {/if}
      {/key}
    </main>
  </div>
  {#if ui.creatorId !== null}<CreatorDrawer />{/if}
{/if}

{#if ui.shortcutsOpen}<ShortcutSheet />{/if}
{#if chord.pending}
  <div class="fixed bottom-4 left-4 z-50 rounded-md border border-border bg-surface-raised px-2 py-1 shadow-md" aria-hidden="true"><kbd>g</kbd> <span class="num text-xs text-fg-muted">…</span></div>
{/if}
<div class="sr-only" aria-live="polite" role="status">{ui.announcement}</div>
<ToastHost />
