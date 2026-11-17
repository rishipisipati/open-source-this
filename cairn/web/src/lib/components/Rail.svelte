<script lang="ts">
  import { router } from '../router.svelte';
  import { session, signOut } from '../session.svelte';
  import { theme, type ThemeMode } from '../theme.svelte';
  import Icon, { type IconName } from './Icon.svelte';
  import Stones from './Stones.svelte';

  const nav: { href: string; label: string; icon: IconName; match: (p: string) => boolean }[] = [
    { href: '/classes', label: 'Class overview', icon: 'class', match: (p) => p === '/' || p.startsWith('/classes') || p.startsWith('/students') || p.startsWith('/results') },
    { href: '/items', label: 'Item bank', icon: 'items', match: (p) => p.startsWith('/items') },
    { href: '/settings', label: 'Settings', icon: 'settings', match: (p) => p.startsWith('/settings') },
  ];
  const modes: { value: ThemeMode; label: string; icon: IconName }[] = [
    { value: 'light', label: 'Light theme', icon: 'sun' },
    { value: 'dark', label: 'Dark theme', icon: 'moon' },
    { value: 'system', label: 'System theme', icon: 'monitor' },
  ];
</script>

<nav aria-label="Main" class="rail sticky top-0 flex h-dvh shrink-0 flex-col border-r border-border bg-surface">
  <a href="/classes" class="flex h-16 items-center gap-2.5 px-5">
    <Stones size={28} />
    <span class="rail-label font-display text-xl font-extrabold">Cairn</span>
  </a>
  <ul class="mt-2 flex flex-col gap-1 px-3">
    {#each nav as n (n.href)}
      {@const active = n.match(router.path)}
      <li>
        <a
          href={n.href}
          title={n.label}
          aria-current={active ? 'page' : undefined}
          class="flex h-10 items-center gap-3 rounded-md px-3 text-sm font-semibold transition-colors {active ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-bg-sunk hover:text-text'}"
        >
          <Icon name={n.icon} size={18} />
          <span class="rail-label">{n.label}</span>
        </a>
      </li>
    {/each}
  </ul>
  <div class="mt-auto flex flex-col gap-3 border-t border-border p-3">
    {#if session.user}
      <div class="flex items-center gap-3 px-2" title="{session.user.name} ({session.user.role})">
        <span class="flex size-8 shrink-0 items-center justify-center rounded-pill bg-accent-soft text-sm font-bold text-accent" aria-hidden="true">
          {session.user.name.split(' ').map((s) => s[0]).join('').slice(0, 2)}
        </span>
        <span class="rail-label min-w-0">
          <span class="block truncate text-sm font-semibold">{session.user.name}</span>
          <span class="block text-xs text-muted capitalize">{session.user.role}</span>
        </span>
      </div>
    {/if}
    <div role="radiogroup" aria-label="Theme" class="rail-theme flex gap-1 rounded-md border border-border p-0.5">
      {#each modes as m (m.value)}
        <button
          type="button"
          role="radio"
          aria-checked={theme.mode === m.value}
          aria-label={m.label}
          title={m.label}
          class="flex h-8 flex-1 items-center justify-center rounded-sm {theme.mode === m.value ? 'bg-accent-soft text-accent' : 'text-muted hover:text-text'}"
          onclick={() => theme.set(m.value)}
        >
          <Icon name={m.icon} />
        </button>
      {/each}
    </div>
    <button type="button" class="flex h-9 items-center gap-3 rounded-md px-3 text-sm font-semibold text-muted hover:bg-bg-sunk hover:text-text" title="Sign out" onclick={signOut}>
      <Icon name="signout" size={18} />
      <span class="rail-label">Sign out</span>
    </button>
  </div>
</nav>

<style>
  .rail { width: var(--rail-width); }
  @media (max-width: 1099px) {
    .rail { width: var(--rail-width-collapsed); }
    .rail-label { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
    .rail-theme { flex-direction: column; }
  }
</style>
