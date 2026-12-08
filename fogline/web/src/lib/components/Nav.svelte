<script lang="ts">
  import { router, href } from '../router.svelte';
  import { connection } from '../stores/connection.svelte';
  import { session } from '../stores/session.svelte';
  import { theme } from '../stores/theme.svelte';
  import Icon from './Icon.svelte';
  import Logo from './Logo.svelte';
  import Modal from './Modal.svelte';

  const items = [
    { name: 'live', label: 'Live', icon: 'live', path: '/live' },
    { name: 'matches', label: 'Matches', icon: 'matches', path: '/matches' },
    { name: 'trends', label: 'Trends', icon: 'trends', path: '/trends' },
    { name: 'setup', label: 'Setup', icon: 'setup', path: '/setup' },
  ] as const;

  let menuOpen = $state(false);
  const active = $derived(router.route.name === 'review' ? 'matches' : router.route.name);
  const receiving = $derived(connection.value?.state === 'receiving');
  const themeLabel = $derived(theme.value === 'dark' ? 'Dark' : theme.value === 'light' ? 'Light' : 'System');
  const themeIcon = $derived(theme.value === 'dark' ? 'moon' : theme.value === 'light' ? 'sun' : 'monitor');

  // Close the mobile menu after navigating.
  $effect(() => {
    void router.path;
    menuOpen = false;
  });
</script>

{#snippet links()}
  <ul class="flex flex-col gap-1">
    {#each items as it (it.name)}
      {@const on = active === it.name}
      <li>
        <a
          href={href(it.path)}
          aria-current={on ? 'page' : undefined}
          class="relative flex h-9 items-center gap-3 rounded-md px-3 text-[15px] {on
            ? 'bg-surface-2 text-fg'
            : 'text-muted hover:bg-surface-2 hover:text-fg'}"
        >
          {#if on}<span class="absolute inset-y-1.5 left-0 w-0.5 rounded-full bg-accent" aria-hidden="true"></span>{/if}
          <Icon name={it.icon} />
          <span class="flex-1">{it.label}</span>
          {#if it.name === 'live'}
            <span class="size-2 rounded-full {receiving ? 'bg-good' : 'bg-faint'}" aria-hidden="true"></span>
            <span class="sr-only">{receiving ? ', receiving packets' : ', idle'}</span>
          {/if}
        </a>
      </li>
    {/each}
  </ul>
{/snippet}

{#snippet footer()}
  <div class="flex flex-col gap-1">
    <button
      type="button"
      class="flex h-9 items-center gap-3 rounded-md px-3 text-sm text-muted hover:bg-surface-2 hover:text-fg"
      onclick={() => theme.cycle()}
      aria-label="Theme: {themeLabel}. Switch theme"
    >
      <Icon name={themeIcon} size={16} />Theme: {themeLabel}
    </button>
    <button
      type="button"
      class="flex h-9 items-center gap-3 rounded-md px-3 text-sm text-muted hover:bg-surface-2 hover:text-fg"
      onclick={() => session.signOut()}
    >
      <Icon name="sign-out" size={16} />Sign out
    </button>
  </div>
{/snippet}

<!-- Rail at 900 px and up -->
<aside class="sticky top-0 hidden h-dvh self-start w-52 shrink-0 flex-col border-r border-line bg-bg px-3 py-5 min-[900px]:flex">
  <a href={href('/matches')} class="mb-8 px-3"><Logo /></a>
  <nav aria-label="Main" class="flex-1">{@render links()}</nav>
  {@render footer()}
</aside>

<!-- Top bar below 900 px -->
<header class="sticky top-0 z-30 flex h-14 items-center justify-between border-b border-line bg-bg px-4 min-[900px]:hidden">
  <a href={href('/matches')}><Logo /></a>
  <button
    type="button"
    class="flex size-9 items-center justify-center rounded-md text-fg hover:bg-surface-2"
    aria-label="Open menu"
    aria-expanded={menuOpen}
    onclick={() => (menuOpen = true)}
  >
    <Icon name="menu" size={20} />
  </button>
</header>
<Modal bind:open={menuOpen} title="Menu" variant="drawer">
  <div class="flex h-full flex-col justify-between gap-8">
    <nav aria-label="Main">{@render links()}</nav>
    {@render footer()}
  </div>
</Modal>
