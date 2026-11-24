<script lang="ts">
  import { onMount } from 'svelte';
  import { router, NAV } from './lib/router.svelte';
  import { session } from './lib/stores/session.svelte';
  import { lookups } from './lib/stores/lookups.svelte';
  import { theme } from './lib/stores/theme.svelte';
  import { setUnauthorizedHandler } from './lib/api/client';
  import { isTyping } from './lib/components/rowNav';
  import TopBar from './lib/components/TopBar.svelte';
  import ToastHost from './lib/components/ToastHost.svelte';
  import ShortcutSheet from './lib/components/ShortcutSheet.svelte';
  import Spinner from './lib/components/Spinner.svelte';
  import EmptyState from './lib/components/EmptyState.svelte';
  import Button from './lib/components/Button.svelte';
  import SignIn from './routes/SignIn.svelte';
  import Inventory from './routes/Inventory.svelte';
  import BestBuy from './routes/BestBuy.svelte';
  import Dispatch from './routes/dispatch/Dispatch.svelte';
  import Loads from './routes/Loads.svelte';
  import Setup from './routes/Setup.svelte';

  let sheetOpen = $state(false);
  let gPending = false;
  let gTimer: ReturnType<typeof setTimeout> | undefined;

  const TITLES: Record<string, string> = {
    signin: 'Sign in',
    inventory: 'Inventory',
    'best-buy': 'Best Buy',
    dispatch: 'Dispatch Board',
    loads: 'Loads',
    setup: 'Simulator & Setup',
    notfound: 'Not found',
  };

  onMount(() => {
    setUnauthorizedHandler(() => {
      if (session.status === 'signed-in') {
        session.signedOut();
        lookups.reset();
        router.go(`/sign-in?next=${encodeURIComponent(location.pathname + location.search)}`, { replace: true });
      }
    });
    void session.boot();
  });

  // Route guard: wait for /me, then redirect between sign-in and app.
  $effect(() => {
    if (session.status === 'signed-out' && router.route !== 'signin') {
      const next = location.pathname === '/' ? '' : `?next=${encodeURIComponent(location.pathname + location.search)}`;
      router.go(`/sign-in${next}`, { replace: true });
    } else if (session.status === 'signed-in' && router.route === 'signin') {
      router.go(router.query.get('next') || '/inventory', { replace: true });
    } else if (session.status === 'signed-in' && location.pathname === '/') {
      router.go('/inventory', { replace: true });
    }
  });

  $effect(() => {
    document.title = `${TITLES[router.route] ?? 'Ullage'} · Ullage`;
  });

  function onkeydown(e: KeyboardEvent) {
    if (session.status !== 'signed-in' || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
    if (isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (gPending) {
      gPending = false;
      clearTimeout(gTimer);
      const n = NAV.find((x) => x.key === e.key);
      if (n) {
        e.preventDefault();
        router.go(n.path);
      }
      return;
    }
    if (e.key === 'g') {
      gPending = true;
      gTimer = setTimeout(() => (gPending = false), 1200);
    } else if (e.key === '?') {
      e.preventDefault();
      sheetOpen = true;
    } else if (e.key === 't') {
      theme.cycle();
    } else if (e.key === '/') {
      const s = document.querySelector<HTMLInputElement>('[data-search]');
      if (s) {
        e.preventDefault();
        s.focus();
      }
    }
  }
</script>

<svelte:window {onkeydown} />

<a href="#main" class="sr-only z-50 rounded-sm bg-surface px-3 py-2 focus:not-sr-only focus:fixed focus:left-2 focus:top-2">Skip to content</a>

<div class="u-narrow-banner border-b border-warn/40 bg-warn-soft px-4 py-2 text-center text-sm text-ink" role="note">
  Ullage is built for desktop planning screens (1100 px or wider).
</div>

{#if session.status === 'unknown'}
  <div class="grid h-screen place-items-center text-ink-2" aria-busy="true">
    <span class="flex items-center gap-2"><Spinner /> Loading Ullage</span>
  </div>
{:else if router.route === 'signin'}
  <main id="main"><SignIn /></main>
{:else if session.status === 'signed-in'}
  <div class="flex min-h-screen flex-col">
    <TopBar />
    <main id="main" class="flex min-h-0 flex-1 flex-col">
      {#if router.route === 'inventory'}<Inventory />
      {:else if router.route === 'best-buy'}<BestBuy />
      {:else if router.route === 'dispatch'}<Dispatch />
      {:else if router.route === 'loads'}<Loads />
      {:else if router.route === 'setup'}<Setup />
      {:else}
        <h1 class="sr-only">Page not found</h1>
        <EmptyState message="This page doesn't exist. Head back to Inventory.">
          {#snippet action()}<Button variant="primary" onclick={() => router.go('/inventory')}>Open Inventory</Button>{/snippet}
        </EmptyState>
      {/if}
    </main>
  </div>
{/if}

<ToastHost />
<ShortcutSheet open={sheetOpen} onclose={() => (sheetOpen = false)} />

<style>
  .u-narrow-banner { display: none; }
  @media (max-width: 1099px) { .u-narrow-banner { display: block; } }
</style>
