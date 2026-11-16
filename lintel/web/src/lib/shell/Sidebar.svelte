<script lang="ts">
  import Icon, { type IconName } from '../ui/Icon.svelte';
  import Logo from '../ui/Logo.svelte';
  import { router } from '../router.svelte';
  import { session } from '../stores/session.svelte';
  import { theme } from '../stores/theme.svelte';

  const items: { href: string; label: string; icon: IconName; key: string; match: string[] }[] = [
    { href: '/overview', label: 'Overview', icon: 'overview', key: 'g o', match: ['overview'] },
    { href: '/people', label: 'People', icon: 'people', key: 'g p', match: ['people'] },
    { href: '/groups', label: 'Groups', icon: 'groups', key: 'g g', match: ['groups'] },
    { href: '/apps', label: 'Apps', icon: 'apps', key: 'g a', match: ['apps'] },
    { href: '/policies', label: 'Policies', icon: 'policies', key: 'g l', match: ['policies', 'studio'] },
  ];
  const themeLabel = $derived(theme.pref === 'system' ? 'System' : theme.pref === 'light' ? 'Light' : 'Dark');
  async function signOut() {
    await session.logout();
    router.go('/signin');
  }
</script>

<aside class="flex h-full w-14 shrink-0 flex-col border-r border-border bg-bg min-[1100px]:w-[232px]">
  <div class="flex h-14 items-center px-4"><a href="/overview" aria-label="Lintel home" class="rounded-sm"><span class="hidden min-[1100px]:inline"><Logo /></span><span class="min-[1100px]:hidden"><Logo text={false} /></span></a></div>
  <nav aria-label="Main" class="flex-1 px-2 py-2">
    <ul class="space-y-0.5">
      {#each items as it (it.href)}
        {@const current = it.match.includes(router.route.name)}
        <li>
          <a
            href={it.href}
            aria-current={current ? 'page' : undefined}
            title={it.label}
            class="group relative flex h-9 items-center gap-3 rounded-sm px-3 text-sm
              {current ? 'bg-accent-soft font-semibold text-fg before:absolute before:inset-y-1 before:left-0 before:w-0.5 before:rounded-full before:bg-accent' : 'text-muted hover:bg-sunken hover:text-fg'}"
          >
            <Icon name={it.icon} class={current ? 'text-accent' : ''} />
            <span class="hidden flex-1 min-[1100px]:inline">{it.label}</span>
            <span class="hidden font-mono text-2xs {current ? 'text-muted' : 'text-faint'} opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100 min-[1100px]:inline {current ? 'opacity-100' : ''}" aria-hidden="true">{it.key}</span>
          </a>
        </li>
      {/each}
    </ul>
  </nav>
  <div class="space-y-1 border-t border-border p-2">
    <button type="button" class="flex h-8 w-full items-center gap-3 rounded-sm px-3 text-sm text-muted hover:bg-sunken hover:text-fg" onclick={() => theme.cycle()} aria-label="Theme: {themeLabel}. Change theme">
      <Icon name={theme.pref === 'system' ? 'monitor' : theme.pref === 'light' ? 'sun' : 'moon'} />
      <span class="hidden min-[1100px]:inline">Theme: {themeLabel}</span>
    </button>
    {#if session.user}
      <div class="hidden px-3 py-1 min-[1100px]:block">
        <p class="truncate text-sm font-semibold">{session.user.display_name}</p>
        <p class="truncate text-xs text-muted">{session.user.email}</p>
      </div>
    {/if}
    <button type="button" class="flex h-8 w-full items-center gap-3 rounded-sm px-3 text-sm text-muted hover:bg-sunken hover:text-fg" onclick={signOut} aria-label="Sign out">
      <Icon name="logout" /><span class="hidden min-[1100px]:inline">Sign out</span>
    </button>
  </div>
</aside>
