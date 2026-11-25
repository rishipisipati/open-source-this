<script lang="ts">
  import { router, link } from '../router.svelte';
  import { ROUTES } from '../../routes';
  // Left nav rail (56px): icon + 10px label per screen, g-key hint in the title.
  const nav = ROUTES.filter((r) => r.nav !== false);
  const ICONS: Record<string, string> = {
    '/search': 'M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13Zm4.6-1.9L20 20',
    '/review': 'M6 3.5h9l3.5 3.5v13.5H6zM9 10h7M9 13.5h7M9 17h4',
    '/privilege': 'M12 3l7.5 3v5.5c0 4.4-3.2 8-7.5 9.5-4.3-1.5-7.5-5.1-7.5-9.5V6z',
    '/productions': 'M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9',
    '/matter': 'M4.5 20V10M10 20V4M15.5 20v-7M21 20H3',
  };
</script>

<nav aria-label="Main" class="flex w-14 flex-none flex-col items-center gap-1 border-r border-line bg-surface py-2">
  {#each nav as n (n.path)}
    {@const on = router.path === n.path || (router.path === '/' && n.path === '/search')}
    <a
      href={n.path}
      onclick={link}
      aria-current={on ? 'page' : undefined}
      title={n.key ? `${n.title ?? n.label} (g then ${n.key})` : undefined}
      class="w-focus flex w-12 flex-col items-center gap-0.5 rounded-md py-1.5 text-[10px] font-medium {on ? 'bg-accent-soft text-accent-ink' : 'text-ink-2 hover:bg-surface-2 hover:text-ink'}"
    >
      <svg width="20" height="20" viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d={ICONS[n.path]} stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" /></svg>
      {n.label}
    </a>
  {/each}
</nav>
