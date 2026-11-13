<script lang="ts">
  import Search from '@lucide/svelte/icons/search';
  import Moon from '@lucide/svelte/icons/moon';
  import Sun from '@lucide/svelte/icons/sun';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Menu from '@lucide/svelte/icons/menu';
  import CircleUser from '@lucide/svelte/icons/circle-user';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import IconButton from '../components/IconButton.svelte';
  import { page } from '../stores/page.svelte';
  import { theme, overlays } from '../stores/ui.svelte';
  import { session } from '../stores/session.svelte';
  import { modKey } from '../stores/shortcuts.svelte';
  import { API_BASE } from '../api/client';

  let { onsignout }: { onsignout: () => void } = $props();
  let menuOpen = $state(false);
  const themeIcon = $derived(theme.pref === 'dark' ? Moon : theme.pref === 'light' ? Sun : Monitor);
</script>

<header class="@container flex h-topbar shrink-0 items-center gap-3.5 border-b border-border bg-bg pr-5 pl-4 md:pl-6">
  <button
    type="button"
    class="grid size-8 place-items-center rounded-sm text-text-muted hover:bg-surface-hover md:hidden"
    aria-label="Open navigation"
    aria-expanded={overlays.mobileNav}
    aria-controls="sidebar"
    onclick={() => (overlays.mobileNav = !overlays.mobileNav)}
  >
    <Menu size={18} strokeWidth={1.6} />
  </button>
  {#if overlays.navCollapsed}
    <span class="hidden lg:inline-flex"><IconButton label="Expand sidebar" icon={PanelLeft} onclick={() => (overlays.navCollapsed = false)} /></span>
  {/if}
  <nav aria-label="Breadcrumb" class="min-w-0 shrink-[0.5]">
    <ol class="flex items-center gap-2 text-sm whitespace-nowrap text-text-muted">
      {#each page.crumbs as c, i (i)}
        {#if i > 0}<li aria-hidden="true" class="text-border-strong {i - 1 < page.crumbs.length - 2 ? 'hidden @[1100px]:block' : ''}">/</li>{/if}
        <li class="min-w-0 truncate {i < page.crumbs.length - 2 ? 'hidden @[1100px]:block' : ''} {i === page.crumbs.length - 1 ? 'max-w-[22rem]' : ''}">
          {#if i === page.crumbs.length - 1}
            <span class="font-semibold text-text" aria-current="page">{c.label}</span>
          {:else if c.href}
            <a href={c.href} class="no-underline hover:text-text">{c.label}</a>
          {:else}{c.label}{/if}
        </li>
      {/each}
    </ol>
  </nav>
  {#if page.status}
    <span
      class="pill hidden shrink-0 whitespace-nowrap @[760px]:inline {page.status.tone === 'trace' ? 'bg-trace-soft text-trace' : page.status.tone === 'warn' ? 'bg-warning-soft text-warning' : '!font-medium !tracking-normal !normal-case text-text-muted'}"
      role="status">{page.status.text}</span
    >
  {/if}

  <button
    type="button"
    class="ml-auto hidden h-8 w-[300px] min-w-[150px] shrink items-center @[1000px]:flex gap-2 rounded-sm whitespace-nowrap border border-border bg-surface pr-1.5 pl-2.5 text-sm text-text-muted transition-colors hover:border-border-strong"
    aria-keyshortcuts="Meta+K Control+K"
    onclick={() => overlays.openPalette()}
  >
    <Search size={16} strokeWidth={1.6} aria-hidden="true" class="shrink-0" /><span class="min-w-0 truncate">Search or run a command</span><kbd class="kbd ml-auto shrink-0" aria-hidden="true">{modKey}K</kbd>
  </button>
  <span class="ml-auto @[1000px]:hidden"><IconButton label="Search or run a command" icon={Search} onclick={() => overlays.openPalette()} /></span>
  <IconButton label="Theme: {theme.label()}. Switch to {theme.nextLabel()}" icon={themeIcon} onclick={() => theme.cycle()} />

  {#if page.actions}
    <div class="flex items-center gap-2">{@render page.actions()}</div>
  {/if}

  <div class="relative">
    <IconButton label="Account menu" icon={CircleUser} aria-haspopup="menu" aria-expanded={menuOpen} onclick={() => (menuOpen = !menuOpen)} />
    {#if menuOpen}
      <div
        role="menu"
        tabindex="-1"
        aria-label="Account"
        class="absolute top-full right-0 z-50 mt-1 w-56 rounded-md border border-border bg-surface-raised py-1 text-sm shadow-md"
        onkeydown={(e) => {
          if (e.key === 'Escape') {
            e.stopPropagation();
            menuOpen = false;
          }
        }}
        onfocusout={(e) => {
          if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node)) menuOpen = false;
        }}
      >
        <p class="px-3 py-1.5 text-xs text-text-muted" role="presentation">Signed in as <b class="font-semibold text-text">{session.user?.username ?? '—'}</b></p>
        <a role="menuitem" href="{API_BASE}/docs" rel="external" target="_blank" class="block px-3 py-1.5 no-underline hover:bg-surface-hover">API docs ↗</a>
        <button role="menuitem" type="button" class="block w-full px-3 py-1.5 text-left hover:bg-surface-hover" onclick={() => ((menuOpen = false), (overlays.shortcuts = true))}>Keyboard shortcuts <kbd class="kbd float-right">?</kbd></button>
        <button role="menuitem" type="button" class="block w-full px-3 py-1.5 text-left hover:bg-surface-hover" onclick={() => ((menuOpen = false), onsignout())}>Sign out</button>
      </div>
    {/if}
  </div>
</header>
