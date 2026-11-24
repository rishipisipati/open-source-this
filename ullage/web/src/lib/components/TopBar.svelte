<script lang="ts">
  import { NAV, router, link } from '../router.svelte';
  import { session } from '../stores/session.svelte';
  import { dayShort, hm } from '../format';
  import Logo from './Logo.svelte';
  import ThemeToggle from './ThemeToggle.svelte';

  let menuOpen = $state(false);
  let menuBtn: HTMLButtonElement | null = $state(null);

  function onWindowClick(e: MouseEvent) {
    if (menuOpen && !(e.target as Element).closest('[data-user-menu]')) menuOpen = false;
  }
</script>

<svelte:window onclick={onWindowClick} />

<header class="sticky top-0 z-30 flex h-14 items-center gap-7 border-b border-line bg-surface px-5">
  <a href="/inventory" onclick={link} class="rounded-sm" aria-label="Ullage home"><Logo /></a>
  <nav aria-label="Main" class="flex h-full items-stretch gap-1">
    {#each NAV as n (n.name)}
      <a
        href={n.path}
        onclick={link}
        aria-current={router.route === n.name ? 'page' : undefined}
        title="g then {n.key}"
        class="mt-0.5 flex items-center border-b-2 px-3 font-medium {router.route === n.name
          ? 'border-accent text-ink'
          : 'border-transparent text-ink-2 hover:text-ink'}">{n.label}</a
      >
    {/each}
  </nav>
  <div class="flex-1"></div>
  <span class="num rounded-sm bg-surface-2 px-2.5 py-1 text-xs text-ink-2" aria-live="polite" data-testid="sim-clock">
    {#if session.clock}{dayShort(session.clock.now)} · {hm(session.clock.now)} sim{:else}sim clock n/a{/if}
  </span>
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
      {session.user?.name ?? 'Planner'}
    </button>
    {#if menuOpen}
      <div role="menu" class="absolute right-0 top-10 w-52 rounded-md border border-line bg-surface p-1 shadow-[var(--shadow-2)]">
        <p class="truncate px-2.5 py-1.5 text-xs text-ink-3">{session.user?.email}</p>
        <button
          role="menuitem"
          type="button"
          class="w-full rounded-sm px-2.5 py-1.5 text-left hover:bg-surface-2"
          onclick={async () => {
            menuOpen = false;
            await session.signOut();
            router.go('/sign-in');
          }}
          onkeydown={(e) => {
            if (e.key === 'Escape') {
              menuOpen = false;
              menuBtn?.focus();
            }
          }}>Sign out</button
        >
      </div>
    {/if}
  </div>
</header>
