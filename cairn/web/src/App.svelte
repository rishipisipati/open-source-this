<script lang="ts">
  import { onMount } from 'svelte';
  import Rail from './lib/components/Rail.svelte';
  import ShortcutSheet from './lib/components/ShortcutSheet.svelte';
  import Stones from './lib/components/Stones.svelte';
  import ToastHost from './lib/components/ToastHost.svelte';
  import Button from './lib/components/Button.svelte';
  import { match, navigate, router } from './lib/router.svelte';
  import { boot, session } from './lib/session.svelte';
  import { dialogOpen, hasModifier, isTyping } from './lib/shortcuts';
  import SignIn from './routes/SignIn.svelte';
  import ClassOverview from './routes/ClassOverview.svelte';
  import Student from './routes/Student.svelte';
  import TestSession from './routes/TestSession.svelte';
  import Result from './routes/Result.svelte';
  import ItemBank from './routes/ItemBank.svelte';
  import Settings from './routes/Settings.svelte';
  import NotFound from './routes/NotFound.svelte';

  onMount(() => {
    void boot();
  });

  const route = $derived.by(() => {
    const p = router.path.replace(/\/+$/, '') || '/';
    if (p === '/sign-in') return { name: 'sign-in' as const, params: {} };
    if (p === '/' || p === '/classes') return { name: 'classes' as const, params: {} };
    let m = match('/classes/:classId', p);
    if (m) return { name: 'classes' as const, params: m };
    if ((m = match('/students/:studentId', p))) return { name: 'student' as const, params: m };
    if (p === '/test/new') return { name: 'test' as const, params: {} };
    if ((m = match('/test/:sessionId', p))) return { name: 'test' as const, params: m };
    if ((m = match('/results/:sessionId', p))) return { name: 'result' as const, params: m };
    if (p === '/items') return { name: 'items' as const, params: {} };
    if (p === '/settings') return { name: 'settings' as const, params: {} };
    return { name: 'not-found' as const, params: {} };
  });
  const bare = $derived(route.name === 'sign-in' || route.name === 'test');

  $effect(() => {
    if (session.status === 'signed-in' && route.name === 'sign-in') {
      const next = new URLSearchParams(router.search).get('next');
      navigate(next && next.startsWith('/') && !next.startsWith('//') ? next : '/classes', { replace: true });
    }
  });

  let sheetOpen = $state(false);
  let gPending = false;
  let gTimer: ReturnType<typeof setTimeout> | undefined;

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || isTyping(e) || hasModifier(e) || bare || session.status !== 'signed-in') return;
    if (dialogOpen() && e.key !== 'Escape') return;
    if (gPending) {
      gPending = false;
      clearTimeout(gTimer);
      const dest = { c: '/classes', b: '/items', s: '/settings' }[e.key];
      if (dest) {
        e.preventDefault();
        navigate(dest);
      }
      return;
    }
    if (e.key === 'g') {
      gPending = true;
      gTimer = setTimeout(() => (gPending = false), 1200);
      return;
    }
    if (e.key === '?') {
      e.preventDefault();
      sheetOpen = true;
      return;
    }
    if (e.key === '/') {
      const el = document.querySelector<HTMLElement>('[data-search]');
      if (el) {
        e.preventDefault();
        el.focus();
      }
    }
  }
</script>

<svelte:window {onkeydown} />

<a href="#main" class="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[70] focus:rounded-md focus:bg-surface focus:px-4 focus:py-2 focus:shadow-md" data-external
  onclick={(e) => { e.preventDefault(); document.getElementById('main')?.focus(); }}>Skip to content</a>

{#if route.name === 'sign-in'}
  <SignIn />
{:else if session.status === 'unknown' || session.status === 'signed-out'}
  <main id="main" tabindex="-1" class="flex min-h-dvh items-center justify-center" aria-busy="true">
    <h1 class="sr-only">Loading Cairn</h1>
    <Stones size={40} class="stone-pulse" />
  </main>
{:else if session.status === 'offline'}
  <main id="main" tabindex="-1" class="flex min-h-dvh flex-col items-center justify-center gap-4 p-6 text-center">
    <Stones size={40} />
    <h1 class="font-display text-2xl font-extrabold">Cairn</h1>
    <p role="alert">Cannot reach the Cairn server. Check that it is running, then try again.</p>
    <Button variant="primary" onclick={() => { session.status = 'unknown'; void boot(); }}>Try again</Button>
  </main>
{:else if route.name === 'test'}
  {#key router.path}<TestSession sessionId={route.params.sessionId ?? null} />{/key}
{:else}
  <div class="flex min-h-dvh">
    <Rail />
    <main id="main" tabindex="-1" class="min-w-0 flex-1 focus:outline-none">
      <div class="mx-auto max-w-[80rem] p-6">
        {#if route.name === 'classes'}
          {#key route.params.classId}<ClassOverview classId={route.params.classId ?? null} />{/key}
        {:else if route.name === 'student'}
          {#key route.params.studentId}<Student studentId={route.params.studentId ?? ''} />{/key}
        {:else if route.name === 'result'}
          {#key route.params.sessionId}<Result sessionId={route.params.sessionId ?? ''} />{/key}
        {:else if route.name === 'items'}
          <ItemBank />
        {:else if route.name === 'settings'}
          <Settings />
        {:else}
          <NotFound />
        {/if}
      </div>
    </main>
  </div>
{/if}

{#if sheetOpen}<ShortcutSheet onclose={() => (sheetOpen = false)} />{/if}
<ToastHost />
