<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { router } from './lib/router.svelte';
  import { session } from './lib/stores/session.svelte';
  import { layers } from './lib/stores/layers.svelte';
  import { ui } from './lib/stores/palette.svelte';
  import { chrome } from './lib/stores/chrome.svelte';
  import { setUnauthenticatedHandler } from './lib/api/client';
  import { isTyping } from './lib/util';
  import Sidebar from './lib/shell/Sidebar.svelte';
  import Topbar from './lib/shell/Topbar.svelte';
  import CommandPalette from './lib/shell/CommandPalette.svelte';
  import ShortcutSheet from './lib/shell/ShortcutSheet.svelte';
  import Toaster from './lib/ui/Toaster.svelte';
  import SignIn from './routes/SignIn.svelte';
  import SignInMfa from './routes/SignInMfa.svelte';
  import Overview from './routes/Overview.svelte';
  import People from './routes/People.svelte';
  import Groups from './routes/Groups.svelte';
  import Apps from './routes/Apps.svelte';
  import Policies from './routes/Policies.svelte';
  import PolicyStudio from './routes/studio/PolicyStudio.svelte';
  import NotFound from './routes/NotFound.svelte';

  const route = $derived(router.route);
  const isPublic = $derived(route.name === 'signin' || route.name === 'mfa');

  setUnauthenticatedHandler(() => {
    if (!isPublic) {
      session.user = null;
      const back = location.pathname + location.search;
      router.go(`/signin${back && back !== '/' ? `?next=${encodeURIComponent(back)}` : ''}`, { replace: true });
    }
  });

  onMount(() => {
    session.load();
  });

  // Guard console routes: unauthenticated or non-admin -> /signin.
  $effect(() => {
    if (!session.checked || isPublic) return;
    if (!session.user || !session.user.is_admin) {
      const back = location.pathname + location.search;
      if (session.user) router.go('/signin?reason=not-admin', { replace: true });
      else router.go(back !== '/' ? `/signin?next=${encodeURIComponent(back)}` : '/signin', { replace: true });
    }
  });

  // Focus the page H1 on route change (not on query-only changes).
  let lastPath = '';
  $effect(() => {
    const p = router.path;
    if (p === lastPath) return;
    const first = lastPath === '';
    lastPath = p;
    chrome.crumb = null;
    chrome.draft = null;
    if (first) return;
    tick().then(() => setTimeout(() => document.querySelector<HTMLElement>('[data-page-title]')?.focus(), 30));
  });

  let gPending = false;
  let gTimer: ReturnType<typeof setTimeout> | undefined;
  function onkey(e: KeyboardEvent) {
    if (isPublic || !session.user) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      ui.palette = !ui.palette;
      return;
    }
    if (isTyping(e) || e.ctrlKey || e.metaKey || e.altKey || layers.any) return;
    if (gPending) {
      gPending = false;
      clearTimeout(gTimer);
      const map: Record<string, string> = { o: '/overview', p: '/people', g: '/groups', a: '/apps', l: '/policies' };
      const to = map[e.key];
      if (to) {
        e.preventDefault();
        router.go(to);
      }
      return;
    }
    if (e.key === 'g') {
      gPending = true;
      gTimer = setTimeout(() => (gPending = false), 1200);
    } else if (e.key === '/') {
      const s = document.querySelector<HTMLElement>('[data-page-search]');
      if (s) {
        e.preventDefault();
        s.focus();
      }
    } else if (e.key === '?') {
      e.preventDefault();
      ui.shortcuts = true;
    }
  }
</script>

<svelte:window onkeydown={onkey} />

{#if isPublic}
  {#if route.name === 'signin'}<SignIn />{:else}<SignInMfa />{/if}
{:else if !session.checked || !session.user?.is_admin}
  <div class="flex h-screen items-center justify-center text-sm text-muted" role="status" aria-busy="true">Loading Lintel…</div>
{:else}
  <a href="#main" class="sr-only-focusable fixed left-2 top-2 z-[70] rounded-sm bg-raised px-3 py-2 text-sm shadow-md" data-external onclick={(e) => { e.preventDefault(); document.getElementById('main')?.focus(); }}>Skip to content</a>
  <div class="flex h-screen overflow-hidden bg-bg text-fg">
    <Sidebar />
    <div class="flex min-w-0 flex-1 flex-col">
      <Topbar />
      <main id="main" tabindex="-1" class="min-h-0 flex-1 overflow-y-auto outline-none">
        {#key route.name}
          {#if route.name === 'overview'}<Overview />
          {:else if route.name === 'people'}<People />
          {:else if route.name === 'groups'}<Groups />
          {:else if route.name === 'apps'}<Apps />
          {:else if route.name === 'policies'}<Policies />
          {:else if route.name === 'studio'}{#key route.id}<PolicyStudio id={route.id} />{/key}
          {:else}<NotFound />{/if}
        {/key}
      </main>
    </div>
  </div>
  {#if ui.palette}<CommandPalette onclose={() => (ui.palette = false)} />{/if}
  {#if ui.shortcuts}<ShortcutSheet onclose={() => (ui.shortcuts = false)} />{/if}
{/if}
<Toaster />
