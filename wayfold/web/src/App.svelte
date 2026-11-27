<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { router } from './lib/router.svelte';
  import { session } from './lib/stores/session.svelte';
  import { theme } from './lib/stores/theme.svelte';
  import { setUnauthorizedHandler } from './lib/api/client';
  import { isTyping } from './lib/components/rowNav';
  import { HOME, ROUTES, hrefFor, matchRoute, routeParams } from './routes';
  import { tripContext } from './lib/stores/trip.svelte';
  import TopBar from './lib/components/TopBar.svelte';
  import ToastHost from './lib/components/ToastHost.svelte';
  import Spinner from './lib/components/Spinner.svelte';
  import SignIn from './routes/SignIn.svelte';
  import NotFound from './routes/NotFound.svelte';

  // App shell: boots the session, guards routes, renders the top bar + current route.
  const signingIn = $derived(router.path === '/sign-in');
  const current = $derived(matchRoute(router.path));
  let gPending = false;
  let gTimer: ReturnType<typeof setTimeout> | undefined;

  onMount(() => {
    // Any 401 outside login/me = session expired: back to sign-in, then return here.
    setUnauthorizedHandler(() => {
      if (session.status === 'signed-in') {
        session.signedOut();
        router.go(`/sign-in?next=${encodeURIComponent(location.pathname + location.search)}`, { replace: true });
      }
    });
    void session.boot();
  });

  // Route guard: wait for /me, then redirect between sign-in and app.
  $effect(() => {
    if (session.status === 'signed-out' && !signingIn) {
      const here = location.pathname + location.search;
      const next = here === HOME ? '' : `?next=${encodeURIComponent(here)}`;
      router.go(`/sign-in${next}`, { replace: true });
    } else if (session.status === 'signed-in' && signingIn) {
      const n = router.query.get('next');
      router.go(n && n.startsWith('/') && !n.startsWith('//') ? n : HOME, { replace: true });
    }
  });

  // Trip-scoped routes (/trips/:id/...) open that trip for the nav, Planner, Discover and Party.
  $effect(() => {
    const id = current ? Number(routeParams(current, router.path)?.id) : NaN;
    if (Number.isInteger(id) && id > 0 && session.status === 'signed-in') untrack(() => tripContext.open(id));
  });

  $effect(() => {
    const t = signingIn ? 'Sign in' : current ? (current.title ?? current.label) : 'Not found';
    document.title = `${t} · Wayfold`;
  });

  // Global shortcuts: "g then <key>" navigates (keys from ROUTES), "t" cycles the theme.
  function onkeydown(e: KeyboardEvent) {
    if (session.status !== 'signed-in' || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
    if (isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (gPending) {
      gPending = false;
      clearTimeout(gTimer);
      const r = ROUTES.find((x) => x.key === e.key);
      const href = r ? hrefFor(r) : null;
      if (href) {
        e.preventDefault();
        router.go(href);
      }
      return;
    }
    if (e.key === 'g') {
      gPending = true;
      gTimer = setTimeout(() => (gPending = false), 1200);
    } else if (e.key === 't') {
      theme.cycle();
    }
  }
</script>

<svelte:window {onkeydown} />

<a href="#main" class="sr-only z-50 rounded-sm bg-surface px-3 py-2 focus:not-sr-only focus:fixed focus:left-2 focus:top-2">Skip to content</a>

{#if session.status === 'unknown'}
  <div class="grid h-screen place-items-center text-ink-2" aria-busy="true">
    <span class="flex items-center gap-2"><Spinner /> Loading Wayfold</span>
  </div>
{:else if signingIn}
  <main id="main"><SignIn /></main>
{:else if session.status === 'signed-in'}
  <div class="flex min-h-screen flex-col">
    <TopBar>
      <!-- Optional status slot (e.g. a clock or environment chip):
      {#snippet status()}<span class="num rounded-sm bg-surface-2 px-2.5 py-1 text-xs text-ink-2">...</span>{/snippet} -->
    </TopBar>
    <main id="main" class="flex min-h-0 flex-1 flex-col">
      {#if current}
        <current.component />
      {:else}
        <NotFound />
      {/if}
    </main>
  </div>
{/if}

<ToastHost />
