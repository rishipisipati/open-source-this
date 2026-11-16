<script lang="ts">
  import Icon from '../ui/Icon.svelte';
  import { router } from '../router.svelte';
  import { chrome } from '../stores/chrome.svelte';
  import { ui } from '../stores/palette.svelte';

  const SECTION: Record<string, { label: string; href: string }> = {
    overview: { label: 'Overview', href: '/overview' },
    people: { label: 'People', href: '/people' },
    groups: { label: 'Groups', href: '/groups' },
    apps: { label: 'Apps', href: '/apps' },
    policies: { label: 'Policies', href: '/policies' },
    studio: { label: 'Policies', href: '/policies' },
  };
  const sec = $derived(SECTION[router.route.name]);
  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
  const isPolicies = $derived(router.route.name === 'policies' || router.route.name === 'studio');
</script>

<header class="flex h-12 shrink-0 items-center gap-4 border-b border-border bg-bg px-6">
  <nav aria-label="Breadcrumb" class="min-w-0 flex-1">
    <ol class="flex items-center gap-1.5 text-sm">
      {#if sec}
        <li class={chrome.crumb ? 'text-muted' : 'font-semibold'}>
          {#if chrome.crumb}<a href={sec.href} class="hover:text-fg hover:underline">{sec.label}</a>{:else}<span aria-current="page">{sec.label}</span>{/if}
        </li>
        {#if chrome.crumb}<li aria-hidden="true" class="text-faint">/</li><li class="truncate font-semibold" aria-current="page">{chrome.crumb}</li>{/if}
      {/if}
    </ol>
  </nav>
  {#if isPolicies && chrome.draft}
    <p class="hidden text-xs text-muted md:block" aria-live="polite">{chrome.draft}</p>
  {/if}
  <button
    type="button"
    onclick={() => (ui.palette = true)}
    aria-keyshortcuts="Control+K Meta+K"
    class="flex h-8 w-[320px] max-w-[45vw] items-center gap-2 rounded-sm border border-border-strong bg-raised px-3 text-sm text-faint hover:border-fg/40"
  >
    <Icon name="search" size={14} />
    <span class="flex-1 truncate text-left">Search or jump to…</span>
    <kbd class="kbd">{mac ? '⌘' : 'Ctrl'} K</kbd>
  </button>
</header>
