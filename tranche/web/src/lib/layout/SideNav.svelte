<script lang="ts">
  import LayoutDashboard from '@lucide/svelte/icons/layout-dashboard';
  import Table from '@lucide/svelte/icons/table';
  import List from '@lucide/svelte/icons/list';
  import Users from '@lucide/svelte/icons/users';
  import Layers from '@lucide/svelte/icons/layers';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import ChartColumnDecreasing from '@lucide/svelte/icons/chart-column-decreasing';
  import Settings from '@lucide/svelte/icons/settings';
  import CalendarClock from '@lucide/svelte/icons/calendar-clock';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import type { Component } from 'svelte';
  import Logo from '../components/Logo.svelte';
  import CompanySwitcher from './CompanySwitcher.svelte';
  import { router, cpath, type RouteName } from '../router.svelte';
  import { session } from '../stores/session.svelte';
  import { overlays } from '../stores/ui.svelte';
  import { fmtDate, fmtShares } from '../format';

  let { asOfCount = null, collapsed = false }: { asOfCount?: number | null; collapsed?: boolean } = $props();

  interface Item {
    label: string;
    icon: Component<{ size?: number; strokeWidth?: number }>;
    sub: string;
    keys: string;
    match: RouteName[];
  }
  const company: Item[] = [
    { label: 'Overview', icon: LayoutDashboard, sub: '', keys: 'G O', match: ['overview'] },
    { label: 'Cap table', icon: Table, sub: '/captable', keys: 'G C', match: ['captable'] },
    { label: 'Ledger', icon: List, sub: '/ledger', keys: 'G L', match: ['ledger', 'ledger-new', 'ledger-tx', 'ledger-import'] },
    { label: 'Stakeholders', icon: Users, sub: '/stakeholders', keys: 'G S', match: ['stakeholders', 'stakeholder', 'stakeholders-new'] },
    { label: 'Share classes', icon: Layers, sub: '/classes', keys: 'G K', match: ['classes', 'class', 'classes-new'] },
  ];
  const modeling: Item[] = [
    { label: 'Round modeler', icon: SlidersHorizontal, sub: '/rounds', keys: 'G R', match: ['rounds', 'round', 'rounds-compare'] },
    { label: 'Exit waterfall', icon: ChartColumnDecreasing, sub: '/exit', keys: 'G E', match: ['exit'] },
  ];
  const cid = $derived(session.company?.id ?? router.route.params.cid ?? '');
  const today = new Date().toISOString().slice(0, 10);
</script>

{#snippet navItem(it: Item)}
  {@const active = it.match.includes(router.route.name)}
  <li>
    <a
      href={cpath(cid, it.sub)}
      aria-current={active ? 'page' : undefined}
      title={collapsed ? it.label : undefined}
      class="nav-item flex h-8 items-center gap-2.5 rounded-sm px-2 text-sm font-medium text-text-muted no-underline transition-colors duration-[var(--duration-instant)] hover:bg-surface-hover hover:text-text {active ? 'is-active' : ''} {collapsed ? 'justify-center' : ''}"
    >
      <it.icon size={16} strokeWidth={1.6} />
      {#if !collapsed}
        <span class="flex-1 truncate">{it.label}</span>
        <kbd class="num text-2xs font-medium text-text-muted">{it.keys}</kbd>
      {:else}
        <span class="vh">{it.label}</span>
      {/if}
    </a>
  </li>
{/snippet}

<nav id="sidebar" aria-label="Company" class="flex h-full flex-col bg-surface px-3 pt-3.5 pb-3">
  <div class="flex items-center justify-between px-1.5 pb-3.5">
    <a href={cid ? cpath(cid) : '/'} aria-label="Tranche home" class="rounded-sm">
      <Logo wordmark={!collapsed} />
    </a>
    {#if !collapsed}
      <button type="button" class="hidden size-6 place-items-center rounded-sm text-text-muted hover:text-text lg:grid" aria-label="Collapse sidebar ([)" title="Collapse sidebar" onclick={() => (overlays.navCollapsed = true)}>
        <PanelLeft size={14} strokeWidth={1.6} />
      </button>
    {/if}
  </div>
  <div class="mb-3.5"><CompanySwitcher {collapsed} /></div>

  {#if !collapsed}<p class="caps-label mx-2 mt-2.5 mb-1">Company</p>{/if}
  <ul class="grid gap-px">
    {#each company as it (it.label)}{@render navItem(it)}{/each}
  </ul>
  {#if !collapsed}<p class="caps-label mx-2 mt-4 mb-1">Modeling</p>{:else}<hr class="my-3 border-border" />{/if}
  <ul class="grid gap-px">
    {#each modeling as it (it.label)}{@render navItem(it)}{/each}
  </ul>

  <div class="mt-auto grid gap-2.5 pt-4">
    {#if !collapsed && session.company}
      <a
        href={cpath(cid, '/captable')}
        class="block rounded-md border border-dashed border-border-strong px-2.5 py-2 text-xs leading-[17px] text-text-muted no-underline hover:border-text-subtle"
        title="Open the timeline scrubber"
      >
        <CalendarClock size={12} strokeWidth={1.6} class="mr-1 inline align-[-1px]" aria-hidden="true" />Modeling from the ledger <b class="font-semibold text-text">as of {fmtDate(today)}</b>{#if asOfCount !== null}
          · <span class="num">{fmtShares(asOfCount)}</span> transactions{/if}
      </a>
    {/if}
    <ul class="grid">
      <li>
        <a
          href={cpath(cid, '/settings')}
          aria-current={router.route.name === 'settings' ? 'page' : undefined}
          class="nav-item flex h-8 items-center gap-2.5 rounded-sm px-2 text-sm font-medium text-text-muted no-underline hover:bg-surface-hover hover:text-text {router.route.name === 'settings' ? 'is-active' : ''} {collapsed ? 'justify-center' : ''}"
          ><Settings size={16} strokeWidth={1.6} />{#if !collapsed}Settings{:else}<span class="vh">Settings</span>{/if}</a
        >
      </li>
    </ul>
    {#if !collapsed}
      <p class="px-1 text-2xs leading-[15px] text-text-muted">Modeling tool — not legal, tax or investment advice.</p>
    {/if}
  </div>
</nav>

<style>
  .nav-item.is-active {
    background: var(--color-accent-soft);
    color: var(--color-text);
    font-weight: 600;
  }
  .nav-item.is-active :global(svg) {
    color: var(--color-accent);
  }
</style>
