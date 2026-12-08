<script lang="ts">
  import { onMount } from 'svelte';
  import Nav from './lib/components/Nav.svelte';
  import ShortcutHelp from './lib/components/ShortcutHelp.svelte';
  import Toaster from './lib/components/Toaster.svelte';
  import StateBlock from './lib/components/StateBlock.svelte';
  import Button from './lib/components/Button.svelte';
  import { router, navigate, href } from './lib/router.svelte';
  import { session } from './lib/stores/session.svelte';
  import { connection } from './lib/stores/connection.svelte';
  import { help, typing, dialogOpen, plainKey } from './lib/stores/shortcuts.svelte';
  import SignIn from './routes/SignIn.svelte';
  import Live from './routes/Live.svelte';
  import Matches from './routes/Matches.svelte';
  import Review from './routes/Review.svelte';
  import Trends from './routes/Trends.svelte';
  import Setup from './routes/Setup.svelte';

  onMount(() => {
    void session.check();
  });

  // Route guard and home redirect.
  $effect(() => {
    const name = router.route.name;
    if (session.status === 'out' && name !== 'signin') navigate('/signin', { replace: true });
    else if (session.status === 'in' && (name === 'home' || name === 'signin'))
      navigate(session.liveMatchId ? '/live' : '/matches', { replace: true });
  });

  // The nav dot: Live drives it from its stream, Setup polls every 2 s, elsewhere every 5 s.
  $effect(() => {
    if (session.status !== 'in') connection.poll(0);
    else if (router.route.name === 'live') connection.poll(0);
    else if (router.route.name === 'setup') connection.poll(2000);
    else connection.poll(5000);
  });

  const titles: Record<string, string> = {
    signin: 'Sign in',
    live: 'Live',
    matches: 'Matches',
    review: 'Match review',
    trends: 'Trends',
    setup: 'Setup',
  };
  $effect(() => {
    const t = titles[router.route.name];
    document.title = t ? `${t} · Fogline` : 'Fogline';
  });

  let gPending = false;
  let gTimer: ReturnType<typeof setTimeout> | undefined;
  function onKey(e: KeyboardEvent) {
    if (session.status !== 'in' || typing(e) || !plainKey(e) || e.defaultPrevented) return;
    if (e.key === '?') {
      if (dialogOpen() && !help.open) return;
      e.preventDefault();
      help.open = !help.open;
      return;
    }
    if (dialogOpen()) return;
    if (gPending) {
      gPending = false;
      clearTimeout(gTimer);
      const dest = { l: '/live', m: '/matches', t: '/trends', s: '/setup' }[e.key];
      if (dest) {
        e.preventDefault();
        navigate(dest);
      }
      return;
    }
    if (e.key === 'g') {
      gPending = true;
      gTimer = setTimeout(() => (gPending = false), 1200);
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if router.route.name === 'signin'}
  <SignIn />
{:else if session.status === 'in'}
  <div class="flex min-h-dvh flex-col min-[900px]:flex-row">
    <Nav />
    <main class="min-w-0 flex-1 px-4 py-6 sm:px-6" id="main">
      <div class="mx-auto w-full max-w-[1280px]">
        {#if router.route.name === 'live'}
          <Live />
        {:else if router.route.name === 'matches'}
          <Matches />
        {:else if router.route.name === 'review'}
          {#key router.route.id}<Review id={router.route.id} />{/key}
        {:else if router.route.name === 'trends'}
          <Trends />
        {:else if router.route.name === 'setup'}
          <Setup />
        {:else if router.route.name === 'notfound'}
          <h1 class="sr-only">Page not found</h1>
          <StateBlock title="This page isn't here." body="Check the address, or go back to your matches.">
            {#snippet actions()}<Button variant="primary" href={href('/matches')}>Open matches</Button>{/snippet}
          </StateBlock>
        {/if}
      </div>
    </main>
  </div>
  <ShortcutHelp />
{/if}
<Toaster />
