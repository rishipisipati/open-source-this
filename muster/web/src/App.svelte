<script lang="ts">
  import { onMount } from 'svelte';
  import Palette from './lib/components/Palette.svelte';
  import RunScriptModal from './lib/components/RunScriptModal.svelte';
  import ShortcutSheet from './lib/components/ShortcutSheet.svelte';
  import Sidebar from './lib/components/Sidebar.svelte';
  import StatePanel from './lib/components/StatePanel.svelte';
  import Toaster from './lib/components/Toaster.svelte';
  import { isTypingTarget } from './lib/format';
  import { gPending, markHandled, setGPending } from './lib/keys';
  import { match, router } from './lib/router.svelte';
  import { layers } from './lib/stores/layers.svelte';
  import { live } from './lib/stores/live.svelte';
  import { prefs } from './lib/stores/prefs.svelte';
  import { session } from './lib/stores/session.svelte';
  import { ui } from './lib/stores/ui.svelte';
  import Alerts from './routes/Alerts.svelte';
  import Automation from './routes/Automation.svelte';
  import Device from './routes/Device.svelte';
  import Fleet from './routes/Fleet.svelte';
  import Patches from './routes/Patches.svelte';
  import SignIn from './routes/SignIn.svelte';

  let narrow = $state(false);
  onMount(() => {
    const mq = window.matchMedia('(max-width: 1099px)');
    narrow = mq.matches;
    mq.addEventListener('change', (e) => (narrow = e.matches));
    void session.boot();
  });

  const collapsed = $derived(narrow || prefs.sidebarCollapsed);

  // start / stop the live stream with the session
  $effect(() => {
    if (session.me) live.start();
    else live.stop();
  });

  // auth gate
  $effect(() => {
    if (!session.booted || session.bootError) return;
    if (!session.me && router.path !== '/signin') {
      const next = router.path + router.search;
      router.navigate(`/signin${next !== '/' ? `?next=${encodeURIComponent(next)}` : ''}`, { replace: true });
    } else if (session.me && router.path === '/signin') {
      const next = router.query.get('next');
      router.navigate(next && next.startsWith('/') && !next.startsWith('//') ? next : '/', { replace: true });
    }
  });

  const route = $derived.by(() => {
    const p = router.path;
    if (p === '/signin') return { name: 'signin' as const };
    if (p === '/') return { name: 'fleet' as const };
    let m = match('/devices/:id', p);
    if (m) return { name: 'device' as const, id: m.id };
    if (p === '/alerts') return { name: 'alerts' as const };
    if (p === '/automation') return { name: 'automation' as const, tab: 'scripts' };
    m = match('/automation/:tab', p);
    if (m && ['scripts', 'runs', 'monitors'].includes(m.tab)) return { name: 'automation' as const, tab: m.tab };
    if (p === '/patches') return { name: 'patches' as const, tab: 'catalogue', rollout: null };
    m = match('/patches/rollouts/:id', p);
    if (m) return { name: 'patches' as const, tab: 'rollouts', rollout: m.id };
    m = match('/patches/:tab', p);
    if (m && ['catalogue', 'rollouts'].includes(m.tab)) return { name: 'patches' as const, tab: m.tab, rollout: null };
    return { name: 'notfound' as const };
  });

  const titles: Record<string, string> = {
    fleet: 'Fleet',
    device: 'Device',
    alerts: 'Alerts',
    automation: 'Automation',
    patches: 'Patches',
    signin: 'Sign in',
    notfound: 'Not found'
  };
  $effect(() => {
    const a = live.summary?.open_alerts.total;
    document.title = `${titles[route.name]}${a ? ` (${a})` : ''} · Muster`;
  });

  function onKey(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      markHandled(e);
      if (session.me) ui.paletteOpen = !ui.paletteOpen;
      return;
    }
    if (e.key === 'Escape') {
      if (layers.closeTop()) {
        e.preventDefault();
        markHandled(e);
      }
      return;
    }
    if (!session.me || isTypingTarget(e) || layers.modalOpen || e.metaKey || e.ctrlKey || e.altKey) return;
    if (gPending()) {
      const to = { f: '/', a: '/alerts', r: '/automation/scripts', p: '/patches/catalogue' }[e.key];
      setGPending(false);
      if (to) {
        e.preventDefault();
        markHandled(e);
        router.navigate(to);
      }
      return;
    }
    if (e.key === 'g') {
      setGPending(true);
      markHandled(e);
    } else if (e.key === '?') {
      markHandled(e);
      ui.shortcutsOpen = true;
    } else if (e.key === '[') {
      markHandled(e);
      prefs.toggleSidebar();
    }
  }

  // same-origin <a href="/..."> navigation without reloads
  function onClick(e: MouseEvent) {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const a = (e.target as HTMLElement).closest('a');
    if (!a || a.target || a.hasAttribute('download')) return;
    const href = a.getAttribute('href');
    if (!href || !href.startsWith('/') || href.startsWith('//')) return;
    e.preventDefault();
    router.navigate(href);
  }
</script>

<svelte:window onkeydown={onKey} />
<svelte:document onclick={onClick} />

{#if !session.booted}
  <div class="boot" aria-busy="true"></div>
{:else if session.bootError}
  <main class="boot">
    <StatePanel kind="error" message={session.bootError} onretry={() => session.boot()} />
  </main>
{:else if route.name === 'signin' || !session.me}
  <SignIn />
{:else}
  <div class="shell">
    <Sidebar {collapsed} />
    <div class="main">
      {#if route.name === 'fleet'}
        <Fleet />
      {:else if route.name === 'device'}
        {#key route.id}<Device id={route.id} />{/key}
      {:else if route.name === 'alerts'}
        <Alerts />
      {:else if route.name === 'automation'}
        <Automation tab={route.tab as 'scripts' | 'runs' | 'monitors'} />
      {:else if route.name === 'patches'}
        <Patches tab={route.tab as 'catalogue' | 'rollouts'} rolloutId={route.rollout} />
      {:else}
        <main class="nf">
          <StatePanel message="There is no page at {router.path}. Check the address or go back to Fleet.">
            <a class="link" href="/">Back to Fleet</a>
          </StatePanel>
        </main>
      {/if}
    </div>
  </div>
  {#if ui.paletteOpen}<Palette onclose={() => (ui.paletteOpen = false)} />{/if}
  {#if ui.shortcutsOpen}<ShortcutSheet onclose={() => (ui.shortcutsOpen = false)} />{/if}
  {#if ui.run}<RunScriptModal deviceIds={ui.run.deviceIds ?? null} scriptId={ui.run.scriptId ?? null} onclose={() => (ui.run = null)} />{/if}
  <div class="sr-only" aria-live="polite" role="status">{live.announcement}</div>
{/if}
<Toaster />

<style>
  .boot { height: 100%; display: grid; place-items: center; background: var(--bg); }
  .shell { display: flex; height: 100%; overflow: hidden; }
  .main { flex: 1; min-width: 0; display: flex; flex-direction: column; height: 100%; overflow: hidden; }
  .nf { flex: 1; display: grid; place-items: center; }
</style>
