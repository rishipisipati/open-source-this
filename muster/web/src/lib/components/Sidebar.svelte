<script lang="ts">
  import { router } from '../router.svelte';
  import { live } from '../stores/live.svelte';
  import { prefs, type ThemePref } from '../stores/prefs.svelte';
  import { session } from '../stores/session.svelte';
  import { ui } from '../stores/ui.svelte';
  import Icon, { type IconName } from './Icon.svelte';
  import Wordmark from './Wordmark.svelte';
  import { ago } from '../format';

  let { collapsed }: { collapsed: boolean } = $props();
  let menuOpen = $state(false);
  let menuRoot: HTMLDivElement | null = $state(null);
  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  const nav: { label: string; to: string; icon: IconName; keys: string; match: string }[] = [
    { label: 'Fleet', to: '/', icon: 'grid', keys: 'g f', match: '/' },
    { label: 'Alerts', to: '/alerts', icon: 'alert', keys: 'g a', match: '/alerts' },
    { label: 'Automation', to: '/automation/scripts', icon: 'terminal', keys: 'g r', match: '/automation' },
    { label: 'Patches', to: '/patches/catalogue', icon: 'download', keys: 'g p', match: '/patches' }
  ];
  const isActive = (m: string) => (m === '/' ? router.path === '/' || router.path.startsWith('/devices') : router.path.startsWith(m));
  const openAlerts = $derived(live.summary?.open_alerts.total ?? 0);
  const connLabel = $derived(
    live.conn === 'live' ? 'Live' : live.conn === 'polling' ? 'Polling' : live.conn === 'offline' ? 'Offline' : 'Connecting'
  );
  const connText = $derived(
    live.updatedAt && live.conn !== 'offline' ? `${connLabel} · updated ${ago(new Date(live.updatedAt).toISOString(), now)}` : connLabel
  );
  const initials = $derived(
    (session.me?.user.display_name ?? 'A')
      .split(/\s+/)
      .map((w) => w[0])
      .join('')
      .slice(0, 2)
      .toUpperCase()
  );
  const themes: { v: ThemePref; label: string; icon: IconName }[] = [
    { v: 'light', label: 'Light', icon: 'sun' },
    { v: 'dark', label: 'Dark', icon: 'moon' },
    { v: 'system', label: 'System', icon: 'monitor' }
  ];
</script>

<svelte:window
  onpointerdown={(e) => {
    if (menuOpen && menuRoot && !menuRoot.contains(e.target as Node)) menuOpen = false;
  }}
/>

<aside class="side" class:collapsed>
  <a href="/" class="brand" aria-label="Muster, Fleet"><Wordmark showText={!collapsed} /></a>
  <nav aria-label="Main">
    {#each nav as n (n.to)}
      <a href={n.to} class:act={isActive(n.match)} aria-current={isActive(n.match) ? 'page' : undefined} title={collapsed ? n.label : undefined}>
        <Icon name={n.icon} />
        {#if !collapsed}<span>{n.label}</span>{/if}
        {#if n.label === 'Alerts' && openAlerts > 0}
          <span class="badge" aria-label="{openAlerts} open">{openAlerts}</span>
        {:else if !collapsed}
          <kbd aria-hidden="true">{n.keys}</kbd>
        {/if}
      </a>
    {/each}
  </nav>
  <div class="foot">
    <div class="conn c-{live.conn}" role="status" title={connLabel}>
      <i aria-hidden="true"></i>
      {#if !collapsed}
        <span>{connText}</span>
      {:else}<span class="sr-only">{connLabel}</span>{/if}
    </div>
    <div class="um" bind:this={menuRoot}>
      <button type="button" class="user" aria-haspopup="menu" aria-expanded={menuOpen} onclick={() => (menuOpen = !menuOpen)}>
        <span class="av" aria-hidden="true">{initials}</span>
        {#if !collapsed}<span class="truncate">{session.me?.user.display_name ?? 'admin'}</span>{/if}
        <span class="sr-only">User menu</span>
      </button>
      {#if menuOpen}
        <div class="menu" role="menu" aria-label="User menu" tabindex="-1" onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); menuOpen = false; } }}>
          <p class="mh">{session.me?.user.email}</p>
          <p class="label mt">Theme</p>
          {#each themes as t (t.v)}
            <button type="button" role="menuitemradio" aria-checked={prefs.theme === t.v} onclick={() => prefs.setTheme(t.v)}>
              <Icon name={t.icon} size={14} />{t.label}{#if prefs.theme === t.v}<Icon name="check" size={14} class="ck" />{/if}
            </button>
          {/each}
          <hr />
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; ui.shortcutsOpen = true; }}><Icon name="keyboard" size={14} />Keyboard shortcuts<kbd>?</kbd></button>
          <button type="button" role="menuitem" onclick={() => { menuOpen = false; prefs.toggleSidebar(); }}><Icon name="sidebar" size={14} />{collapsed ? 'Expand' : 'Collapse'} sidebar<kbd>[</kbd></button>
          <button type="button" role="menuitem" onclick={() => session.logout()}><Icon name="logout" size={14} />Sign out</button>
        </div>
      {/if}
    </div>
  </div>
</aside>

<style>
  .side { width: var(--spacing-sidebar); flex-shrink: 0; background: var(--surface); border-right: 1px solid var(--line); display: flex; flex-direction: column; padding: 12px 8px; height: 100%; }
  .collapsed { width: var(--spacing-sidebar-collapsed); padding: 12px 6px; }
  .brand { padding: 4px 8px 16px; text-decoration: none; display: block; border-radius: var(--radius-sm); }
  .collapsed .brand { padding: 4px 10px 16px; }
  nav { display: flex; flex-direction: column; gap: 2px; }
  nav a { display: flex; align-items: center; gap: 10px; height: 32px; padding: 0 10px; border-radius: var(--radius-sm); color: var(--fg-muted); font-weight: 500; text-decoration: none; position: relative; }
  nav a:hover { background: var(--surface-2); color: var(--fg); }
  nav a.act { background: var(--surface-2); color: var(--fg); }
  nav a.act::before { content: ''; position: absolute; left: 0; top: 6px; bottom: 6px; width: 2px; background: var(--accent); border-radius: 2px; }
  nav a kbd { margin-left: auto; }
  .badge { margin-left: auto; background: var(--crit-soft); color: var(--crit-fg); font-size: 11px; font-weight: 600; padding: 0 6px; border-radius: 999px; line-height: 18px; }
  .collapsed .badge { position: absolute; top: 2px; right: 0; font-size: 10px; padding: 0 4px; line-height: 15px; }
  .foot { margin-top: auto; display: flex; flex-direction: column; gap: 8px; padding: 8px; border-top: 1px solid var(--line); font-size: var(--text-xs); color: var(--fg-muted); }
  .collapsed .foot { padding: 8px 4px; align-items: center; }
  .conn { display: flex; align-items: center; gap: 7px; white-space: nowrap; }
  .conn i { width: 7px; height: 7px; border-radius: 50%; background: var(--fg-subtle); flex-shrink: 0; }
  .c-live i { background: var(--ok); box-shadow: 0 0 0 3px var(--ok-soft); }
  .c-polling i { background: var(--warn); box-shadow: 0 0 0 3px var(--warn-soft); }
  .c-offline i { background: var(--crit); box-shadow: 0 0 0 3px var(--crit-soft); }
  .um { position: relative; }
  .user { all: unset; cursor: pointer; display: flex; align-items: center; gap: 8px; color: var(--fg); padding: 2px; border-radius: var(--radius-sm); max-width: 100%; font-size: var(--text-sm); }
  .user:focus-visible { outline: 2px solid var(--focus-ring); }
  .av { width: 22px; height: 22px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); display: grid; place-items: center; font-size: 11px; font-weight: 600; flex-shrink: 0; }
  .menu { position: absolute; bottom: calc(100% + 6px); left: 0; width: 220px; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2); padding: 6px; z-index: var(--z-modal); animation: pop-in var(--duration-fast); }
  .menu button { all: unset; box-sizing: border-box; cursor: pointer; display: flex; align-items: center; gap: 8px; width: 100%; height: 30px; padding: 0 8px; border-radius: var(--radius-sm); color: var(--fg); font-size: var(--text-sm); }
  .menu button:hover, .menu button:focus-visible { background: var(--surface-2); }
  .menu button :global(.ck) { margin-left: auto; color: var(--accent); }
  .menu kbd { margin-left: auto; }
  .mh { margin: 2px 8px 6px; color: var(--fg-subtle-text); font-size: var(--text-xs); overflow: hidden; text-overflow: ellipsis; }
  .mt { margin: 6px 8px 2px; }
  hr { border: 0; border-top: 1px solid var(--line); margin: 6px 0; }
</style>
