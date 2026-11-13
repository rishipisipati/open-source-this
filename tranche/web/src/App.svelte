<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { router, installLinkInterceptor, cpath } from './lib/router.svelte';
  import { session } from './lib/stores/session.svelte';
  import { overlays, theme, toasts, announcer } from './lib/stores/ui.svelte';
  import { explain } from './lib/stores/explain.svelte';
  import { page } from './lib/stores/page.svelte';
  import { shortcuts, isEditable } from './lib/stores/shortcuts.svelte';
  import { api, unwrap, setUnauthenticatedHandler, API_BASE } from './lib/api/client';
  import { resource } from './lib/stores/resource.svelte';
  import { todayISO } from './lib/format';
  import SideNav from './lib/layout/SideNav.svelte';
  import TopBar from './lib/layout/TopBar.svelte';
  import ExplainPanel from './lib/components/ExplainPanel.svelte';
  import Palette from './lib/components/Palette.svelte';
  import ToastHost from './lib/components/ToastHost.svelte';
  import ShortcutSheet from './lib/components/ShortcutSheet.svelte';
  import Skeleton from './lib/components/Skeleton.svelte';
  import Login from './routes/Login.svelte';
  import Companies from './routes/Companies.svelte';
  import Overview from './routes/Overview.svelte';
  import CapTable from './routes/CapTable.svelte';
  import Ledger from './routes/Ledger.svelte';
  import LedgerImport from './routes/LedgerImport.svelte';
  import Stakeholders from './routes/Stakeholders.svelte';
  import StakeholderDetail from './routes/StakeholderDetail.svelte';
  import ShareClasses from './routes/ShareClasses.svelte';
  import Rounds from './routes/Rounds.svelte';
  import RoundEditor from './routes/RoundEditor.svelte';
  import Compare from './routes/Compare.svelte';
  import Exit from './routes/Exit.svelte';
  import Settings from './routes/Settings.svelte';
  import NotFound from './routes/NotFound.svelte';

  const route = $derived(router.route);
  const cid = $derived(route.params.cid ?? null);
  let companyMissing = $state(false);
  let ready = $state(false);

  setUnauthenticatedHandler(() => {
    if (router.route.name === 'login') return;
    session.user = null;
    const next = location.pathname + location.search;
    toasts.info('Your session expired. Sign in again to continue.');
    void router.navigate(`/login?next=${encodeURIComponent(next)}`, { replace: true, force: true });
  });

  onMount(() => {
    installLinkInterceptor();
    void (async () => {
      const u = await session.check();
      ready = true;
      if (!u && router.route.name !== 'login') {
        const next = location.pathname + location.search;
        await router.navigate(`/login${next && next !== '/' ? `?next=${encodeURIComponent(next)}` : ''}`, { replace: true, force: true });
      }
    })();
  });

  // `/` → last company or the list.
  $effect(() => {
    if (!ready || !session.user || route.name !== 'root') return;
    void session.loadCompanies().then(
      (list) => {
        const last = session.lastCompanyId();
        const c = list.find((x) => x.id === last) ?? (list.length === 1 ? list[0] : undefined);
        void router.navigate(c ? cpath(c.id) : '/companies', { replace: true });
      },
      () => router.navigate('/companies', { replace: true }),
    );
  });

  // Company context for /c/:cid routes.
  $effect(() => {
    if (!ready || !session.user || !cid) return;
    companyMissing = false;
    void session.ensureCompany(cid).then((c) => (companyMissing = !c));
  });

  // Shell data: transaction count for the as-of chip.
  const shellCap = resource(
    () => (cid && session.user ? `captable:${cid}:${todayISO()}` : null),
    async (k) => {
      const [, id] = k.split(':');
      return unwrap(api.GET('/companies/{companyId}/cap-table', { params: { path: { companyId: id as string } } }));
    },
  );
  $effect(() => {
    if (shellCap.data) session.notePalette(shellCap.data);
  });
  const txCount = $derived.by(() => {
    const ev = shellCap.data?.timeline.events;
    const last = ev?.[ev.length - 1];
    return last ? last.cumulativeCount : null;
  });

  // Route change: focus the h1 and announce (jtbd-ia §2.1).
  let firstNav = true;
  $effect(() => {
    void router.navId;
    void router.path;
    overlays.mobileNav = false;
    if (firstNav) {
      firstNav = false;
      return;
    }
    void tick().then(() =>
      setTimeout(() => {
        const h1 = document.querySelector<HTMLElement>('main h1');
        h1?.focus({ preventScroll: true });
        announcer.sayRoute([page.title, session.company?.name].filter(Boolean).join(', '));
      }, 60),
    );
  });

  // Explain deep link (#explain=…), once a page has registered resolvers.
  $effect(() => {
    const h = router.hash;
    if (!session.user || !cid) return;
    const m = /^#explain=(.+)$/.exec(h);
    if (m && m[1]) {
      const id = decodeURIComponent(m[1]);
      if (explain.activeId !== id) setTimeout(() => explain.openById(id), 400);
    }
  });

  // Global keyboard (jtbd-ia §2.4).
  let gPending = false;
  let gTimer: ReturnType<typeof setTimeout> | null = null;
  function onkeydown(e: KeyboardEvent) {
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      if (overlays.palette) overlays.closePalette();
      else if (session.user) overlays.openPalette();
      return;
    }
    if (mod && e.key.toLowerCase() === 's') {
      if (shortcuts.handle('mod+s', e)) e.preventDefault();
      return;
    }
    if (e.key === 'Escape') {
      if (overlays.palette || overlays.shortcuts || overlays.companySwitcher) return;
      if (document.querySelector('[aria-modal="true"]')) return;
      if (explain.isOpen) {
        e.preventDefault();
        explain.close();
      }
      return;
    }
    if (mod || e.altKey || isEditable(e.target) || !session.user || route.name === 'login') return;
    if (document.querySelector('[aria-modal="true"]')) return;

    if (gPending) {
      gPending = false;
      if (gTimer) clearTimeout(gTimer);
      const map: Record<string, string> = { o: '', c: '/captable', l: '/ledger', s: '/stakeholders', k: '/classes', r: '/rounds', e: '/exit' };
      const k = e.key.toLowerCase();
      if (k === 'w') {
        e.preventDefault();
        overlays.companySwitcher = true;
        return;
      }
      if (k in map && session.company) {
        e.preventDefault();
        void router.navigate(cpath(session.company.id, map[k]));
      }
      return;
    }
    if (e.key === 'g') {
      gPending = true;
      gTimer = setTimeout(() => (gPending = false), 1000);
      return;
    }
    if (e.key === '?') {
      e.preventDefault();
      overlays.shortcuts = true;
      return;
    }
    if (e.key === '/') {
      const s = document.querySelector<HTMLElement>('[data-page-search]');
      if (s) {
        e.preventDefault();
        s.focus();
      }
      return;
    }
    if (shortcuts.handle(e.key, e)) {
      e.preventDefault();
      return;
    }
    if (e.key === 't') {
      theme.cycle();
      toasts.info(`Theme: ${theme.label()}`);
    } else if (e.key === '[') {
      overlays.navCollapsed = !overlays.navCollapsed;
    }
  }

  async function signOut() {
    try {
      await unwrap(api.POST('/auth/logout'));
    } catch {
      /* the session is gone either way */
    }
    session.signOut();
    explain.close();
    await router.navigate('/login', { force: true });
    toasts.info('Signed out.');
  }
  function exportLedger() {
    if (!session.company) return;
    const a = document.createElement('a');
    a.href = `${API_BASE}/companies/${session.company.id}/transactions.csv`;
    a.setAttribute('download', '');
    document.body.appendChild(a);
    a.click();
    a.remove();
  }

  let innerWidth = $state(1440);
  const collapsedNav = $derived(overlays.navCollapsed || (innerWidth < 1100 && innerWidth >= 768));
  const inShell = $derived(route.name !== 'login');
  const companyScoped = $derived(!!cid);
</script>

<svelte:window {onkeydown} bind:innerWidth />

<a href="#main" class="vh focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[70] focus:rounded-sm focus:bg-surface-raised focus:px-3 focus:py-2 focus:shadow-md" onclick={(e) => {
  e.preventDefault();
  document.getElementById('main')?.focus();
}}>Skip to main content</a>

{#if !inShell}
  <Login />
{:else if !ready || !session.user}
  <div class="grid h-screen place-items-center" aria-busy="true"><Skeleton w="180px" h="14px" /></div>
{:else}
  <div class="shell grid h-screen {collapsedNav ? 'nav-collapsed' : ''} {explain.isOpen && companyScoped ? 'explain-open' : ''}">
    {#if companyScoped}
      <div class="side border-r border-border {overlays.mobileNav ? 'mobile-open' : ''}">
        <SideNav asOfCount={txCount} collapsed={collapsedNav} />
      </div>
      {#if overlays.mobileNav}
        <div class="backdrop fixed inset-0 z-30 md:hidden" role="presentation" onclick={() => (overlays.mobileNav = false)}></div>
      {/if}
    {/if}
    <div class="col-main flex min-w-0 flex-col">
      <TopBar onsignout={signOut} />
      <main id="main" tabindex="-1" class="min-h-0 flex-1 overflow-y-auto outline-none">
        {#if companyScoped && companyMissing}
          <NotFound what="company" />
        {:else if companyScoped && !session.company}
          <div class="space-y-3 p-6" aria-busy="true"><Skeleton w="220px" h="26px" /><Skeleton h="120px" /></div>
        {:else if route.name === 'companies' || route.name === 'companies-new' || route.name === 'root'}
          <Companies />
        {:else if route.name === 'overview'}
          <Overview />
        {:else if route.name === 'captable'}
          <CapTable />
        {:else if route.name === 'ledger' || route.name === 'ledger-new' || route.name === 'ledger-tx'}
          <Ledger />
        {:else if route.name === 'ledger-import'}
          <LedgerImport />
        {:else if route.name === 'stakeholders' || route.name === 'stakeholders-new'}
          <Stakeholders />
        {:else if route.name === 'stakeholder'}
          {#key route.params.sid}<StakeholderDetail />{/key}
        {:else if route.name === 'classes' || route.name === 'classes-new' || route.name === 'class'}
          <ShareClasses />
        {:else if route.name === 'rounds'}
          <Rounds />
        {:else if route.name === 'rounds-compare'}
          <Compare />
        {:else if route.name === 'round'}
          {#key route.params.scid}<RoundEditor />{/key}
        {:else if route.name === 'exit'}
          <Exit />
        {:else if route.name === 'settings'}
          <Settings />
        {:else}
          <NotFound />
        {/if}
        <footer class="border-t border-border px-6 py-3 text-2xs text-text-muted">
          Tranche v0.1 · <a href="{API_BASE}/docs" rel="external" target="_blank" class="underline-offset-2 hover:underline">API docs ↗</a> · Self-hosted. Your ownership data stays on your infrastructure.
          {#if !companyScoped}<span class="block">Modeling tool — not legal, tax or investment advice.</span>{/if}
        </footer>
      </main>
    </div>
    {#if explain.isOpen && companyScoped}
      <div class="col-explain min-h-0">
        <ExplainPanel />
      </div>
    {/if}
  </div>
{/if}

{#if overlays.palette}<Palette onsignout={signOut} onexportledger={exportLedger} />{/if}
{#if overlays.shortcuts}<ShortcutSheet onclose={() => (overlays.shortcuts = false)} />{/if}
<ToastHost />
<div class="vh" aria-live="polite" id="route-announcer">{announcer.route}</div>
<div class="vh" aria-live="polite">{announcer.polite}</div>

<style>
  .shell {
    grid-template-columns: var(--spacing-sidenav) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
  }
  .shell.explain-open {
    grid-template-columns: var(--spacing-sidenav) minmax(0, 1fr) var(--spacing-explain);
  }
  .shell.nav-collapsed {
    grid-template-columns: var(--spacing-sidenav-collapsed) minmax(0, 1fr);
  }
  .shell.nav-collapsed.explain-open {
    grid-template-columns: var(--spacing-sidenav-collapsed) minmax(0, 1fr) var(--spacing-explain);
  }
  .shell:not(:has(.side)) {
    grid-template-columns: minmax(0, 1fr);
  }
  .side {
    min-height: 0;
    overflow-y: auto;
  }
  .col-explain {
    display: flex;
  }
  .col-explain > :global(*) {
    flex: 1;
  }
  @media (max-width: 1279px) {
    .shell.explain-open,
    .shell.nav-collapsed.explain-open {
      grid-template-columns: var(--spacing-sidenav) minmax(0, 1fr);
    }
    .shell.nav-collapsed.explain-open {
      grid-template-columns: var(--spacing-sidenav-collapsed) minmax(0, 1fr);
    }
    .col-explain {
      position: fixed;
      top: var(--spacing-topbar);
      right: 0;
      bottom: 0;
      width: min(var(--spacing-explain), 100vw);
      z-index: 35;
      box-shadow: var(--shadow-lg);
      animation: slide-in-right var(--duration-slow) var(--ease-in-out);
    }
  }
  @media (max-width: 767px) {
    .shell,
    .shell.explain-open,
    .shell.nav-collapsed,
    .shell.nav-collapsed.explain-open {
      grid-template-columns: minmax(0, 1fr);
    }
    .side {
      position: fixed;
      inset: 0 auto 0 0;
      width: var(--spacing-sidenav);
      z-index: 40;
      transform: translateX(-100%);
      transition: transform var(--duration-slow) var(--ease-in-out);
    }
    .side.mobile-open {
      transform: none;
    }
  }
</style>
