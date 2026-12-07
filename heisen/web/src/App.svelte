<script lang="ts">
  import { router } from './lib/state/router.svelte';
  import { session } from './lib/state/session.svelte';
  import { theme } from './lib/state/theme.svelte';
  import { ui } from './lib/state/ui.svelte';
  import { dispatchScreenKeys, isTyping, overlayOpen } from './lib/state/keys.svelte';
  import Brand from './lib/ui/Brand.svelte';
  import Icon from './lib/ui/Icon.svelte';
  import Toaster from './lib/ui/Toaster.svelte';
  import RunDrawer from './lib/ui/RunDrawer.svelte';
  import QuarantineDrawer from './lib/ui/QuarantineDrawer.svelte';
  import ShortcutSheet from './lib/ui/ShortcutSheet.svelte';
  import UserMenu from './lib/ui/UserMenu.svelte';
  import StateBlock from './lib/ui/StateBlock.svelte';
  import SignIn from './lib/screens/SignIn.svelte';
  import Overview from './lib/screens/Overview.svelte';
  import Tests from './lib/screens/Tests.svelte';
  import TestDetail from './lib/screens/TestDetail.svelte';
  import Runs from './lib/screens/Runs.svelte';
  import Quarantine from './lib/screens/Quarantine.svelte';

  const NAV = [
    { href: '/', key: 'o', label: 'Overview', icon: 'overview', match: ['overview'] },
    { href: '/tests', key: 't', label: 'Tests', icon: 'tests', match: ['tests', 'test'] },
    { href: '/runs', key: 'r', label: 'Runs', icon: 'runs', match: ['runs'] },
    { href: '/quarantine', key: 'q', label: 'Quarantine', icon: 'quarantine', match: ['quarantine'] },
  ];
  const TITLES: Record<string, string> = {
    overview: 'Overview',
    tests: 'Tests',
    test: 'Test',
    runs: 'Runs',
    quarantine: 'Quarantine',
    'sign-in': 'Sign in',
    'not-found': 'Not found',
  };

  void session.probe();

  const route = $derived(router.route);
  $effect(() => {
    document.title = `${TITLES[route.name]} · Heisen`;
  });
  // Auth gate.
  $effect(() => {
    if (session.status === 'signed-out' && route.name !== 'sign-in') {
      session.rememberPath(location.pathname + location.search);
      router.navigate('/sign-in', { replace: true });
    } else if (session.status === 'signed-in' && route.name === 'sign-in') {
      router.navigate('/', { replace: true });
    } else if (session.status === 'signed-in') {
      session.rememberPath(router.path + router.search);
    }
  });

  let gPending = false;
  let gTimer: ReturnType<typeof setTimeout> | undefined;
  function onKey(e: KeyboardEvent) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (session.status !== 'signed-in') return;
    if (e.key === 'Escape' && isTyping(e)) {
      (e.target as HTMLElement).blur();
      return;
    }
    if (isTyping(e) || overlayOpen()) return;
    if (gPending) {
      gPending = false;
      clearTimeout(gTimer);
      const n = NAV.find((x) => x.key === e.key);
      if (n) {
        e.preventDefault();
        router.navigate(n.href);
      }
      return;
    }
    if (dispatchScreenKeys(e)) {
      e.preventDefault();
      return;
    }
    if (e.key === 'g') {
      gPending = true;
      gTimer = setTimeout(() => (gPending = false), 1200);
    } else if (e.key === '?') {
      ui.shortcuts = true;
    } else if (e.key === 't') {
      theme.toggle();
    } else if (e.key === '/') {
      const s = document.querySelector<HTMLInputElement>('[data-search]');
      if (s) {
        e.preventDefault();
        s.focus();
      }
    }
  }
  const current = (m: string[]) => m.includes(route.name);
</script>

<svelte:window onkeydown={onKey} />

{#if route.name === 'sign-in'}
  <SignIn />
{:else if session.status !== 'signed-in'}
  <div class="grid min-h-dvh place-items-center" aria-busy="true">
    {#if session.bootError}
      <StateBlock
        title="Can't reach the Heisen server."
        body={session.bootError}
        onretry={() => session.probe()}
      />
    {:else}
      <span class="sr-only">Loading</span><Brand word={false} />
    {/if}
  </div>
{:else}
  <a href="#main" class="skip">Skip to content</a>
  <div class="shell">
    <nav class="side" aria-label="Primary">
      <div class="px-2 pt-1 pb-4 max-lg:hidden"><Brand /></div>
      <div class="hidden justify-center pt-1 pb-4 max-lg:flex"><Brand word={false} /></div>
      <div class="proj mb-3 max-lg:hidden">
        <b class="block text-sm font-semibold">{session.project?.name ?? session.slug}</b>
        <small class="text-xs text-muted">self-hosted project</small>
      </div>
      <ul class="space-y-0.5">
        {#each NAV as n (n.href)}
          <li>
            <a
              href={n.href}
              class="navlink"
              aria-current={current(n.match) ? 'page' : undefined}
              title="{n.label} (g {n.key})"
            >
              <Icon name={n.icon} />
              <span class="max-lg:sr-only">{n.label}</span>
              <kbd class="kbd ml-auto border-0 max-lg:hidden">g {n.key}</kbd>
            </a>
          </li>
        {/each}
      </ul>
      <div class="mt-auto border-t border-border pt-3">
        <div class="max-lg:hidden"><UserMenu /></div>
        <div class="hidden justify-center max-lg:flex"><UserMenu compact /></div>
      </div>
    </nav>

    <header class="phone-h">
      <Brand />
      <span class="truncate text-xs text-muted">{session.project?.name}</span>
      <div class="ml-auto"><UserMenu compact up={false} /></div>
    </header>

    <main id="main" tabindex="-1" class="min-w-0 outline-none">
      {#key route.name === 'test' ? `test-${route.id}` : route.name}
        {#if route.name === 'overview'}<Overview />
        {:else if route.name === 'tests'}<Tests />
        {:else if route.name === 'test'}<TestDetail id={route.id} />
        {:else if route.name === 'runs'}<Runs />
        {:else if route.name === 'quarantine'}<Quarantine />
        {:else}
          <div class="page">
            <StateBlock title="No such page." body="That address doesn't match a Heisen screen.">
              {#snippet actions()}<a class="btn btn-primary" href="/">Open Overview</a>{/snippet}
            </StateBlock>
          </div>
        {/if}
      {/key}
    </main>

    <nav class="bottom" aria-label="Primary, phone">
      {#each NAV as n (n.href)}
        <a href={n.href} aria-current={current(n.match) ? 'page' : undefined}>
          <Icon name={n.icon} size={18} /><span>{n.label}</span>
        </a>
      {/each}
    </nav>
  </div>
  <RunDrawer />
  <QuarantineDrawer />
  <ShortcutSheet />
{/if}
<Toaster />

<style>
  .skip {
    position: absolute;
    left: 8px;
    top: -40px;
    z-index: 70;
    padding: 6px 10px;
    border-radius: 6px;
    background: var(--h-accent);
    color: var(--h-on-accent);
  }
  .skip:focus {
    top: 8px;
  }
  .shell {
    display: grid;
    align-content: start;
    grid-template-columns: 208px minmax(0, 1fr);
    min-height: 100dvh;
  }
  .side {
    position: sticky;
    top: 0;
    height: 100dvh;
    display: flex;
    flex-direction: column;
    padding: 14px 10px;
    border-right: 1px solid var(--h-border);
    background: var(--h-surface);
  }
  :global(.dark) .side {
    background: var(--h-bg);
  }
  .proj {
    padding: 8px 10px;
    border: 1px solid var(--h-border);
    border-radius: 8px;
    background: var(--h-surface-2);
  }
  .navlink {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 10px;
    border-radius: 7px;
    color: var(--s-muted);
    font-size: 13px;
  }
  .navlink:hover {
    background: var(--h-surface-2);
    color: var(--h-text);
  }
  .navlink[aria-current='page'] {
    background: var(--h-accent-soft);
    color: var(--h-text);
    font-weight: 500;
  }
  .navlink[aria-current='page'] :global(svg) {
    color: var(--h-accent);
  }
  .phone-h,
  .bottom {
    display: none;
  }
  @media (max-width: 1023.98px) {
    .shell {
      grid-template-columns: 56px minmax(0, 1fr);
    }
    .side {
      padding: 14px 6px;
    }
    .navlink {
      justify-content: center;
      height: 40px;
      padding: 0;
    }
  }
  @media (max-width: 639.98px) {
    .shell {
      grid-template-columns: minmax(0, 1fr);
    }
    .side {
      display: none;
    }
    .phone-h {
      display: flex;
      align-items: center;
      gap: 10px;
      height: 52px;
      padding: 0 12px 0 16px;
      padding-top: env(safe-area-inset-top);
      border-bottom: 1px solid var(--h-border);
      background: var(--h-surface);
      position: sticky;
      top: 0;
      z-index: 30;
    }
    .bottom {
      display: grid;
      grid-template-columns: repeat(4, 1fr);
      position: fixed;
      left: 0;
      right: 0;
      bottom: 0;
      z-index: 30;
      height: calc(56px + env(safe-area-inset-bottom));
      padding-bottom: env(safe-area-inset-bottom);
      background: var(--h-surface);
      border-top: 1px solid var(--h-border);
    }
    .bottom a {
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 2px;
      font-size: 11px;
      color: var(--s-muted);
    }
    .bottom a[aria-current='page'] {
      color: var(--h-accent);
      font-weight: 600;
    }
  }
</style>
