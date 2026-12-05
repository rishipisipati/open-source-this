<script lang="ts">
  import type { Snippet } from 'svelte';
  import { router, link } from '../router.svelte';
  import { session } from '../stores/session.svelte';
  import { HOME, ROUTES } from '../../routes';
  import Logo from './Logo.svelte';
  import ThemeToggle from './ThemeToggle.svelte';

  // App shell top bar (44px): Logo, then either the screen's breadcrumb snippet or the nav from ROUTES,
  // an optional centre status (save state), the screen's actions, theme toggle and the account menu.
  let {
    status,
    crumbs,
    actions,
    account = true,
  }: { status?: Snippet; crumbs?: Snippet; actions?: Snippet; account?: boolean } = $props();
  const initials = $derived(
    (session.user?.name ?? '?')
      .split(/\s+/)
      .map((w) => w.charAt(0))
      .join('')
      .slice(0, 2)
      .toUpperCase(),
  );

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

<header class="sticky top-0 z-30 flex h-11 shrink-0 items-center gap-3 border-b border-line bg-surface px-3">
  <a href={HOME} onclick={link} class="shrink-0 rounded-sm" aria-label="Locus home"><Logo /></a>
  {#if crumbs}
    <span class="h-5 w-px shrink-0 bg-line" aria-hidden="true"></span>
    <div class="flex min-w-0 items-center gap-1.5">{@render crumbs()}</div>
  {:else}
  <nav aria-label="Main" class="flex h-full items-stretch gap-1">
    {#each nav as n (n.path)}
      <a
        href={n.path}
        onclick={link}
        aria-current={router.path === n.path ? 'page' : undefined}
        title={n.key ? `g then ${n.key}` : undefined}
        class="mt-0.5 flex items-center border-b-2 px-3 font-medium {router.path === n.path
          ? 'border-accent text-ink'
          : 'border-transparent text-ink-2 hover:text-ink'}">{n.label}</a
      >
    {/each}
  </nav>
  {/if}
  {#if status}<div class="flex min-w-0 shrink items-center">{@render status()}</div>{/if}
  <div class="flex-1"></div>
  {#if actions}<div class="flex items-center gap-1.5">{@render actions()}</div>{/if}
  <ThemeToggle />
  {#if account && session.user}
  <div class="relative" data-user-menu>
    <button
      bind:this={menuBtn}
      type="button"
      class="u-btn u-btn-ghost h-8 w-8 rounded-full px-0"
      aria-haspopup="menu"
      aria-expanded={menuOpen}
      title={session.user?.name}
      onclick={() => (menuOpen = !menuOpen)}
    >
      <span class="grid h-7 w-7 place-items-center rounded-full bg-accent-soft text-2xs font-bold text-accent-ink" aria-hidden="true">
        {initials}
      </span>
      <span class="sr-only">Account, {session.user?.name ?? 'signed in'}</span>
    </button>
    {#if menuOpen}
      <div class="absolute right-0 top-10 z-40 w-52 rounded-md border border-line bg-surface p-1 shadow-[var(--shadow-2)]">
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
  {/if}
</header>
