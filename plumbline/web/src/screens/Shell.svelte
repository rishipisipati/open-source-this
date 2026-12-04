<script lang="ts">
  import { onMount } from 'svelte';
  import { api, onUnauthorized } from '../lib/api/client';
  import { match, navigate, router } from '../lib/router.svelte';
  import { session } from '../lib/session.svelte';
  import { theme } from '../lib/theme.svelte';
  import { pageKey, ui } from '../lib/ui.svelte';
  import ExplainPanel from '../lib/components/ExplainPanel.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Logo from '../lib/components/Logo.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Button from '../lib/components/Button.svelte';
  import ShortcutSheet from './ShortcutSheet.svelte';
  import Items from './items/Items.svelte';
  import Builder from './builder/Builder.svelte';
  import Sittings from './sittings/Sittings.svelte';
  import Results from './results/Results.svelte';

  let boot = $state<'loading' | 'ready' | 'error'>(session.me ? 'ready' : 'loading');
  let menuOpen = $state(false);
  let navOpen = $state(false);

  function toSignIn() {
    session.me = null;
    navigate('/signin?next=' + encodeURIComponent(location.pathname + location.search), { replace: true });
  }

  async function load() {
    boot = 'loading';
    try {
      const r = await api.GET('/api/auth/me');
      if (r.response.status === 401) return toSignIn();
      if (!r.data) throw new Error('me');
      session.me = r.data;
      boot = 'ready';
      void session.loadBlueprint().catch(() => {});
    } catch {
      boot = 'error';
    }
  }
  onMount(() => {
    if (!session.me) void load();
    else void session.loadBlueprint().catch(() => {});
    return onUnauthorized(toSignIn);
  });

  $effect(() => {
    if (router.path === '/' || router.path === '') navigate('/items', { replace: true });
  });

  const nav = [
    { href: '/items', label: 'Items', key: 'i' },
    { href: '/forms', label: 'Forms', key: 'f' },
    { href: '/sittings', label: 'Sittings', key: 's' },
    { href: '/results', label: 'Results', key: 'r' },
  ];
  const section = $derived('/' + (router.path.split('/')[1] ?? ''));
  const route = $derived.by(() => {
    const p = router.path;
    if (p === '/items') return { name: 'items' as const };
    if (p === '/forms') return { name: 'builder' as const, id: null };
    let m = match('/forms/:id', p);
    if (m) return { name: 'builder' as const, id: Number(m.id) };
    if (p === '/sittings') return { name: 'sittings' as const, id: null };
    m = match('/sittings/:id', p);
    if (m) return { name: 'sittings' as const, id: Number(m.id) };
    if (p === '/results') return { name: 'results' as const, id: null };
    m = match('/results/:id', p);
    if (m) return { name: 'results' as const, id: Number(m.id) };
    return { name: 'notfound' as const };
  });
  const titles = { items: 'Items', builder: 'Form builder', sittings: 'Sittings', results: 'Results', notfound: 'Not found' };
  $effect(() => {
    document.title = `${titles[route.name]} · Plumbline`;
  });

  let gPending = false;
  let gTimer: ReturnType<typeof setTimeout> | undefined;
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && menuOpen) {
      menuOpen = false;
      return;
    }
    if (!pageKey(e)) return;
    if (gPending) {
      gPending = false;
      clearTimeout(gTimer);
      const target = nav.find((n) => n.key === e.key.toLowerCase());
      if (target) {
        e.preventDefault();
        navigate(target.href);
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
      ui.shortcutsOpen = true;
      return;
    }
    if (e.key === '/') {
      const s = document.querySelector<HTMLInputElement>('[data-search]');
      if (s) {
        e.preventDefault();
        s.focus();
        s.select();
      }
    }
  }

  async function signOut() {
    menuOpen = false;
    await api.POST('/api/auth/logout').catch(() => {});
    session.me = null;
    navigate('/signin', { replace: true });
  }
  const initials = $derived(
    (session.me?.user.name ?? '?')
      .split(/\s+/)
      .map((s) => s[0])
      .slice(0, 2)
      .join('')
      .toUpperCase(),
  );
  const themeLabel = $derived(theme.mode === 'system' ? 'System' : theme.mode === 'light' ? 'Light' : 'Dark');
</script>

<svelte:window onkeydown={onKey} />

<div class="flex h-screen flex-col bg-bg">
  <a href="#main" class="sr-only-focusable absolute top-2 left-2 z-[70] rounded-md bg-accent px-3 py-1.5 text-sm font-semibold text-on-accent">Skip to content</a>
  <header class="relative z-30 flex h-12 shrink-0 items-center gap-4 border-b border-border bg-surface px-4">
    <a href="/items" class="flex items-center rounded-xs" aria-label="Plumbline home"><Logo /></a>
    <span class="hidden h-5 w-px bg-border lg:block" aria-hidden="true"></span>
    <span class="hidden truncate text-sm text-fg-muted lg:block">{session.me?.program_name ?? 'Certified Cloud Operations Associate'}</span>
    <nav aria-label="Main" class="ml-4 hidden h-full items-stretch gap-1 min-[900px]:flex">
      {#each nav as n (n.href)}
        <a
          href={n.href}
          aria-current={section === n.href ? 'page' : undefined}
          class="relative flex items-center px-3 text-base font-medium transition-colors {section === n.href ? 'text-fg' : 'text-fg-muted hover:text-fg'}"
        >
          {n.label}
          {#if section === n.href}<span class="absolute right-2 bottom-0 left-2 h-0.5 bg-accent" aria-hidden="true"></span>{/if}
        </a>
      {/each}
    </nav>
    <div class="ml-auto flex items-center gap-1">
      <button type="button" class="hidden h-8 items-center gap-1.5 rounded-md px-2 text-sm text-fg-muted hover:bg-surface-2 hover:text-fg sm:flex" onclick={() => (ui.shortcutsOpen = true)}>
        <Kbd>?</Kbd> shortcuts
      </button>
      <button
        type="button"
        class="flex h-8 items-center gap-1.5 rounded-md px-2 text-sm text-fg-muted hover:bg-surface-2 hover:text-fg"
        aria-label="Theme: {themeLabel}. Change theme"
        title="Theme: {themeLabel}"
        onclick={() => theme.cycle()}
        data-testid="theme-toggle"
      >
        <Icon name={theme.mode === 'system' ? 'monitor' : theme.mode === 'light' ? 'sun' : 'moon'} />
        <span class="hidden xl:inline">{themeLabel}</span>
      </button>
      <div class="relative">
        <button
          type="button"
          class="ml-1 flex size-8 items-center justify-center rounded-full bg-accent-soft text-xs font-bold text-accent-fg hover:ring-2 hover:ring-border"
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          aria-label="Account: {session.me?.user.name ?? ''}"
          onclick={() => (menuOpen = !menuOpen)}>{initials}</button
        >
        {#if menuOpen}
          <div class="absolute top-10 right-0 w-56 rounded-md border border-border bg-surface p-1 shadow-md" role="menu" aria-label="Account">
            <div class="px-2.5 py-2">
              <p class="text-sm font-semibold text-fg">{session.me?.user.name}</p>
              <p class="truncate text-xs text-fg-muted">{session.me?.user.email}</p>
            </div>
            <div class="my-1 h-px bg-border"></div>
            <button type="button" role="menuitem" class="flex h-8 w-full items-center gap-2 rounded-sm px-2.5 text-sm text-fg hover:bg-surface-2" onclick={signOut}>
              <Icon name="logout" /> Sign out
            </button>
          </div>
        {/if}
      </div>
      <button
        type="button"
        class="flex size-8 items-center justify-center rounded-md text-fg-muted hover:bg-surface-2 min-[900px]:hidden"
        aria-label="Menu"
        aria-expanded={navOpen}
        aria-controls="mobile-nav"
        onclick={() => (navOpen = !navOpen)}><Icon name="menu" /></button
      >
    </div>
    {#if navOpen}
      <nav id="mobile-nav" aria-label="Main" class="absolute top-12 right-0 left-0 flex flex-col border-b border-border bg-surface p-2 shadow-md min-[900px]:hidden">
        {#each nav as n (n.href)}
          <a href={n.href} onclick={() => (navOpen = false)} aria-current={section === n.href ? 'page' : undefined} class="rounded-md px-3 py-2 text-base {section === n.href ? 'bg-accent-soft text-accent-fg' : 'text-fg'}"
            >{n.label}</a
          >
        {/each}
      </nav>
    {/if}
  </header>

  <main id="main" class="min-h-0 flex-1" tabindex="-1">
    {#if boot === 'loading'}
      <div class="flex flex-col gap-3 p-6" aria-busy="true" aria-label="Loading"><Skeleton w="30%" h={20} /><Skeleton h={14} /><Skeleton w="80%" h={14} /></div>
    {:else if boot === 'error'}
      <EmptyState tone="error" title="Could not reach Plumbline" body="The server returned an error. Check that the API is running, then retry.">
        {#snippet action()}<Button onclick={load}>Retry</Button>{/snippet}
      </EmptyState>
    {:else if route.name === 'items'}
      <Items />
    {:else if route.name === 'builder'}
      {#key route.id}<Builder formId={route.id} />{/key}
    {:else if route.name === 'sittings'}
      <Sittings sittingId={route.id} />
    {:else if route.name === 'results'}
      <Results formId={route.id} />
    {:else}
      <EmptyState title="Page not found" body="This address does not match a Plumbline screen.">
        {#snippet action()}<Button onclick={() => navigate('/items')}>Go to Items</Button>{/snippet}
      </EmptyState>
    {/if}
  </main>
</div>

<ExplainPanel />
<ShortcutSheet />
