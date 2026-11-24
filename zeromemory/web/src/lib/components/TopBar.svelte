<script lang="ts">
  import type { Snippet } from 'svelte';
  import { router, link } from '../router.svelte';
  import { session } from '../stores/session.svelte';
  import { HOME, ROUTES } from '../../routes';
  import Logo from './Logo.svelte';
  import ThemeToggle from './ThemeToggle.svelte';
  import { engineChip, modeLabel } from '../stores/engine.svelte';

  // App shell top bar: nav from the ROUTES array, optional status slot (e.g. a clock chip),
  // theme toggle and user menu with sign-out.
  let { status }: { status?: Snippet } = $props();

  let menuOpen = $state(false);
  let menuBtn: HTMLButtonElement | null = $state(null);
  let firstItem: HTMLButtonElement | null = $state(null);
  const nav = ROUTES.filter((r) => r.nav !== false);

  function onWindowClick(e: MouseEvent) {
    if (menuOpen && !(e.target as Element).closest('[data-user-menu]')) menuOpen = false;
  }
  function closeMenu() {
    menuOpen = false;
    menuBtn?.focus();
  }
  $effect(() => {
    if (menuOpen) firstItem?.focus();
  });
</script>

<svelte:window onclick={onWindowClick} />

<header class="sticky top-0 z-30 flex h-14 items-center gap-3 border-b border-line bg-surface px-4 md:gap-7 md:px-6">
  <a href={HOME} onclick={link} class="shrink-0 rounded-sm" aria-label="Church of Zero Memory home">
    <span class="hidden lg:inline"><Logo /></span><span class="lg:hidden"><Logo wordmark={false} /></span>
  </a>
  <nav aria-label="Main" class="-my-2 flex min-w-0 items-center gap-0.5 overflow-x-auto py-2">
    {#each nav as n (n.path)}
      <a
        href={n.path}
        onclick={link}
        aria-current={router.path === n.path ? 'page' : undefined}
        aria-keyshortcuts={n.key ? `g ${n.key}` : undefined}
        class="u-nav group flex h-8 shrink-0 items-center gap-2 rounded-md px-3 text-[14px] font-medium {router.path === n.path
          ? 'bg-surface-3 text-ink'
          : 'text-ink-2 hover:text-ink'}"
        >{n.label}{#if n.key}<span class="u-navkey hidden" aria-hidden="true"><kbd class="u-kbd">g {n.key}</kbd></span>{/if}</a
      >
    {/each}
  </nav>
  <div class="min-w-0 flex-1"></div>
  {@render status?.()}
  {#if engineChip.mode}
    <span class="hidden shrink-0 items-center gap-2 rounded-pill border border-line-strong px-3 py-1 text-xs text-ink-2 sm:inline-flex" data-testid="mode-chip">
      <i class="h-[7px] w-[7px] rounded-full {engineChip.mode === 'local' ? 'bg-ok' : 'bg-warn'}" aria-hidden="true"></i>{modeLabel(engineChip.mode)}
    </span>
  {/if}
  <div class="hidden sm:block"><ThemeToggle /></div>
  <div class="relative" data-user-menu>
    <button
      bind:this={menuBtn}
      type="button"
      class="u-btn u-btn-ghost h-8 px-2"
      aria-haspopup="menu"
      aria-expanded={menuOpen}
      onclick={() => (menuOpen = !menuOpen)}
    >
      <span class="grid h-6 w-6 place-items-center rounded-full bg-accent-soft text-2xs font-semibold text-accent-ink" aria-hidden="true">
        {(session.user?.name ?? '?').slice(0, 1)}
      </span>
      <span class="hidden md:inline">{session.user?.name ?? 'Account'}</span>
    </button>
    {#if menuOpen}
      <div class="absolute right-0 top-10 w-52 rounded-md border border-line bg-surface p-1 shadow-[var(--shadow-2)]">
        <p class="truncate px-2.5 py-1.5 text-xs text-ink-3">{session.user?.email}</p>
        <div role="menu" aria-label="Account">
        <button
          bind:this={firstItem}
          role="menuitem"
          type="button"
          class="w-full rounded-sm px-2.5 py-1.5 text-left hover:bg-surface-2"
          onclick={async () => {
            menuOpen = false;
            await session.signOut();
            router.go('/sign-in');
          }}
          onkeydown={(e) => {
            if (e.key === 'Escape' || e.key === 'Tab') closeMenu();
          }}>Sign out</button
        >
        </div>
      </div>
    {/if}
  </div>
</header>
