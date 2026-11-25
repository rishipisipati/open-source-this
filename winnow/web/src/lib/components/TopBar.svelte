<script lang="ts">
  import type { Snippet } from 'svelte';
  import { router, link } from '../router.svelte';
  import { session } from '../stores/session.svelte';
  import { HOME } from '../../routes';
  import { matter, sheet } from '../stores/matter.svelte';
  import Logo from './Logo.svelte';
  import ThemeToggle from './ThemeToggle.svelte';

  // App shell top bar (48px): screen title, matter name, quick search, theme, shortcuts, user menu.
  let { status, title }: { status?: Snippet; title: string } = $props();
  let quickQ = $state('');
  let quickEl: HTMLInputElement | null = $state(null);
  function quick(e: SubmitEvent) {
    e.preventDefault();
    router.go(`/search?q=${encodeURIComponent(quickQ)}`);
    quickQ = '';
  }
  export function focusQuick(): boolean {
    if (!quickEl) return false;
    quickEl.focus();
    return true;
  }

  let menuOpen = $state(false);
  let menuBtn: HTMLButtonElement | null = $state(null);
  let firstItem: HTMLButtonElement | null = $state(null);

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

<header class="sticky top-0 z-30 flex h-12 flex-none items-center gap-4 border-b border-line bg-surface px-4">
  <a href={HOME} onclick={link} class="w-14 -ml-4 flex justify-center rounded-sm" aria-label="Winnow home"><Logo wordmark={false} /></a>
  <p class="flex min-w-0 items-baseline gap-2 truncate text-sm"><span class="text-ink-2">{title}</span><span aria-hidden="true" class="text-ink-3">·</span><span class="truncate font-semibold">{matter.value?.name ?? 'Loading matter'}</span></p>
  <div class="flex-1"></div>
  {#if router.path !== '/search' && router.path !== '/review' && router.path !== '/'}
    <form role="search" aria-label="Quick search" onsubmit={quick}>
      <label class="sr-only" for="quick-q">Quick search</label>
      <input id="quick-q" bind:this={quickEl} bind:value={quickQ} class="u-input h-8 w-56" placeholder="Search documents  /" />
    </form>
  {/if}
  {@render status?.()}
  <ThemeToggle />
  <button type="button" class="u-btn u-btn-ghost h-8 w-8" aria-label="Keyboard shortcuts" aria-keyshortcuts="?" onclick={() => (sheet.open = true)}>?</button>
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
