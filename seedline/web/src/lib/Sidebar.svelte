<script lang="ts">
  import Icon from './components/Icon.svelte';
  import Kbd from './components/Kbd.svelte';
  import Segmented from './components/Segmented.svelte';
  import { route, href, type RouteName } from './stores/router.svelte';
  import { session, signOut } from './stores/session.svelte';
  import { theme, setTheme, type ThemePref } from './stores/theme.svelte';
  import { ui } from './stores/ui.svelte';
  import { count } from './format';

  const items: { name: RouteName; label: string; icon: 'overview' | 'requests' | 'rules' | 'creators' | 'outreach'; chord: string }[] = [
    { name: 'overview', label: 'Overview', icon: 'overview', chord: 'o' },
    { name: 'requests', label: 'Requests', icon: 'requests', chord: 'r' },
    { name: 'rules', label: 'Rules', icon: 'rules', chord: 'u' },
    { name: 'creators', label: 'Creators', icon: 'creators', chord: 'c' },
    { name: 'outreach', label: 'Outreach', icon: 'outreach', chord: 'm' },
  ];
  let pref = $state<ThemePref>(theme.pref);
</script>

<nav aria-label="Primary" class="sidebar flex h-full w-(--layout-sidebar) shrink-0 flex-col border-r border-border bg-surface max-[1199px]:w-(--layout-rail)">
  <div class="flex h-14 items-center gap-2.5 px-4 max-[1199px]:justify-center max-[1199px]:px-0">
    <span class="grid size-7 place-items-center rounded-md bg-accent text-fg-on-accent" aria-hidden="true"><Icon name="rules" size={16} /></span>
    <span class="text-base font-semibold tracking-tight max-[1199px]:sr-only">Seedline</span>
  </div>
  <ul class="flex flex-col gap-0.5 px-2 pt-2">
    {#each items as it (it.name)}
      {@const active = route.name === it.name}
      <li>
        <a
          href={href(it.name)}
          aria-current={active ? 'page' : undefined}
          title="{it.label} (g {it.chord})"
          class="relative flex h-8 items-center gap-2.5 rounded-md px-2.5 text-sm max-[1199px]:justify-center max-[1199px]:px-0
            {active ? 'bg-accent-subtle font-[550] text-accent-fg shadow-[inset_2px_0_0_var(--color-accent)]' : 'text-fg-muted hover:bg-surface-sunken hover:text-fg'}"
        >
          <Icon name={it.icon} />
          <span class="flex-1 max-[1199px]:sr-only">{it.label}</span>
          {#if it.name === 'requests' && session.me && session.me.pending_requests > 0}
            <span class="num rounded-pill bg-warn-subtle px-1.5 text-2xs leading-5 font-semibold text-warn-fg max-[1199px]:absolute max-[1199px]:-top-1 max-[1199px]:right-0" aria-label="{session.me.pending_requests} pending">{count(session.me.pending_requests)}</span>
          {:else}
            <span class="max-[1199px]:hidden"><Kbd keys={['g', it.chord]} /></span>
          {/if}
        </a>
      </li>
    {/each}
  </ul>
  <div class="mt-auto flex flex-col gap-2 border-t border-border p-3 max-[1199px]:items-center max-[1199px]:px-1">
    {#if session.me}
      <div class="max-[1199px]:hidden">
        <div class="truncate text-sm font-[550]">{session.me.shop_name}</div>
        <div class="flex justify-between text-xs text-fg-muted"><span>Simulator</span><span class="num" data-testid="sim-day">day {session.me.sim_day}</span></div>
      </div>
    {/if}
    <div class="max-[1199px]:hidden">
      <Segmented label="Theme" size="sm" bind:value={pref} onchange={(v) => setTheme(v)} options={[
        { value: 'light', label: 'Light' }, { value: 'dark', label: 'Dark' }, { value: 'system', label: 'Auto' },
      ]} />
    </div>
    <div class="flex items-center justify-between gap-2 max-[1199px]:flex-col">
      <button type="button" class="flex h-7 items-center gap-1.5 rounded-md px-1 text-xs text-fg-muted hover:text-fg" onclick={() => (ui.shortcutsOpen = true)}>
        <kbd>?</kbd><span class="max-[1199px]:sr-only">shortcuts</span>
      </button>
      <button type="button" class="flex h-7 items-center gap-1.5 rounded-md px-1 text-xs text-fg-muted hover:text-fg" onclick={signOut} title="Sign out">
        <Icon name="logout" size={14} /><span class="max-[1199px]:sr-only">Sign out</span>
      </button>
    </div>
  </div>
</nav>
