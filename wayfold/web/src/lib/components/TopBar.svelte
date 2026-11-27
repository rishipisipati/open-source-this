<script lang="ts">
  import type { Snippet } from 'svelte';
  import { router, link } from '../router.svelte';
  import { session } from '../stores/session.svelte';
  import { HOME, ROUTES, hrefFor, matchRoute } from '../../routes';
  import Logo from './Logo.svelte';
  import ThemeToggle from './ThemeToggle.svelte';

  // App shell top bar: nav from the ROUTES array, optional status slot (e.g. a clock chip),
  // theme toggle and user menu with sign-out.
  let { status }: { status?: Snippet } = $props();

  let menuOpen = $state(false);
  let menuBtn: HTMLButtonElement | null = $state(null);
  let firstItem: HTMLButtonElement | null = $state(null);
  // Trip-scoped routes (`:id`) appear once a trip is open; hrefFor fills in its id.
  const nav = $derived(
    ROUTES.filter((r) => r.nav !== false).flatMap((r) => {
      const href = hrefFor(r);
      return href ? [{ ...r, href }] : [];
    }),
  );
  const active = $derived(matchRoute(router.path));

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

<header class="sticky top-0 z-30 flex h-14 items-center gap-7 border-b border-line bg-surface px-5">
  <a href={HOME} onclick={link} class="rounded-sm" aria-label="Wayfold home"><Logo /></a>
  <nav aria-label="Main" class="flex h-full items-stretch gap-1">
    {#each nav as n (n.path)}
      <a
        href={n.href}
        onclick={link}
        aria-current={active?.path === n.path ? 'page' : undefined}
        title={n.key ? `g then ${n.key}` : undefined}
        class="mt-0.5 flex items-center border-b-2 px-3 font-medium {active?.path === n.path
          ? 'border-accent text-ink'
          : 'border-transparent text-ink-2 hover:text-ink'}">{n.label}</a
      >
    {/each}
  </nav>
  <div class="flex-1"></div>
  {@render status?.()}
  <ThemeToggle />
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
      {session.user?.name ?? 'Account'}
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
