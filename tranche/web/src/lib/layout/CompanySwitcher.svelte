<script lang="ts">
  import { tick } from 'svelte';
  import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
  import Plus from '@lucide/svelte/icons/plus';
  import Building from '@lucide/svelte/icons/building-2';
  import { session, type Company } from '../stores/session.svelte';
  import { overlays } from '../stores/ui.svelte';
  import { router, cpath } from '../router.svelte';
  import { fmtDate, initials } from '../format';

  let { collapsed = false }: { collapsed?: boolean } = $props();
  let btn: HTMLButtonElement | undefined = $state();
  let input: HTMLInputElement | undefined = $state();
  let q = $state('');
  let active = $state(0);
  const open = $derived(overlays.companySwitcher);

  const list = $derived((session.companies ?? []).filter((c) => c.name.toLowerCase().includes(q.trim().toLowerCase())));

  $effect(() => {
    if (open) {
      q = '';
      active = Math.max(0, list.findIndex((c) => c.id === session.company?.id));
      void session.loadCompanies().catch(() => {});
      void tick().then(() => input?.focus());
    }
  });

  function close(focusButton = true) {
    overlays.companySwitcher = false;
    if (focusButton) btn?.focus();
  }

  /** Keep the current section; drop entity segments and query params. */
  function sectionPath(c: Company): string {
    const n = router.route.name;
    const sub: Record<string, string> = {
      overview: '',
      captable: '/captable',
      ledger: '/ledger',
      'ledger-new': '/ledger',
      'ledger-tx': '/ledger',
      'ledger-import': '/ledger',
      stakeholders: '/stakeholders',
      stakeholder: '/stakeholders',
      'stakeholders-new': '/stakeholders',
      classes: '/classes',
      class: '/classes',
      'classes-new': '/classes',
      rounds: '/rounds',
      round: '/rounds',
      'rounds-compare': '/rounds',
      exit: '/exit',
      settings: '/settings',
    };
    return cpath(c.id, sub[n] ?? '');
  }
  function choose(c: Company) {
    close(false);
    session.setCompany(c);
    session.palette = {};
    void router.navigate(sectionPath(c));
  }
  function onkey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      active = Math.min(list.length - 1, active + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      active = Math.max(0, active - 1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const c = list[active];
      if (c) choose(c);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  }
  const c = $derived(session.company);
</script>

<div class="relative">
  <button
    bind:this={btn}
    type="button"
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={collapsed ? `Company: ${c?.name ?? 'none'}. Switch company` : undefined}
    class="flex w-full items-center gap-[9px] rounded-md border border-border bg-surface-raised p-2 text-left transition-colors hover:border-border-strong {collapsed ? 'justify-center p-1.5' : ''}"
    onclick={() => (overlays.companySwitcher = !open)}
  >
    <span aria-hidden="true" class="grid size-7 shrink-0 place-items-center rounded-sm bg-text text-2xs font-semibold tracking-[0.02em] text-bg">{c ? initials(c.name) : '—'}</span>
    {#if !collapsed}
      <span class="min-w-0 flex-1">
        <strong class="block truncate text-xs leading-[17px] font-semibold">{c?.name ?? 'Choose a company'}</strong>
        <span class="block truncate text-2xs leading-[15px] text-text-muted">{c?.lastTxDate ? `Ledger to ${fmtDate(c.lastTxDate)}` : c ? c.currency : ''}</span>
      </span>
      <span class="vh">, switch company</span>
      <ChevronsUpDown size={14} strokeWidth={1.6} class="text-text-muted" aria-hidden="true" />
    {/if}
  </button>

  {#if open}
    <div
      class="absolute top-full left-0 z-50 mt-1 w-64 rounded-md border border-border bg-surface-raised shadow-md"
      style="animation:pop-in var(--duration-base) var(--ease-out)"
      role="presentation"
      onfocusout={(e) => {
        if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node) && e.relatedTarget !== btn) close(false);
      }}
    >
      <div class="border-b border-border p-2">
        <input
          bind:this={input}
          bind:value={q}
          class="input input-sm"
          role="combobox"
          aria-label="Filter companies"
          aria-expanded="true"
          aria-controls="company-list"
          aria-activedescendant={list[active] ? `company-opt-${list[active]?.id}` : undefined}
          placeholder="Filter companies"
          onkeydown={onkey}
        />
      </div>
      <ul id="company-list" role="listbox" aria-label="Companies" class="max-h-64 overflow-auto py-1">
        {#each list as co, i (co.id)}
          <li
            id="company-opt-{co.id}"
            role="option"
            aria-selected={co.id === session.company?.id}
            class="flex cursor-pointer items-center gap-2 px-2.5 py-1.5 text-sm {i === active ? 'bg-accent-soft' : ''}"
            onmousedown={(e) => {
              e.preventDefault();
              choose(co);
            }}
            onmousemove={() => (active = i)}
          >
            <span class="grid size-6 place-items-center rounded-sm bg-surface-sunken text-2xs font-semibold">{initials(co.name)}</span>
            <span class="min-w-0 flex-1">
              <span class="block truncate font-medium">{co.name}</span>
              <span class="block text-xs text-text-muted">as of {fmtDate(co.lastTxDate)}</span>
            </span>
          </li>
        {:else}
          <li class="px-3 py-2 text-sm text-text-muted" role="presentation">{session.companies ? `No companies match “${q}”.` : 'Loading…'}</li>
        {/each}
      </ul>
      <div class="grid border-t border-border py-1 text-sm">
        <a href="/companies" class="flex items-center gap-2 px-2.5 py-1.5 hover:bg-surface-hover" onclick={() => close(false)}><Building size={14} strokeWidth={1.6} aria-hidden="true" />All companies</a>
        <a href="/companies/new" class="flex items-center gap-2 px-2.5 py-1.5 hover:bg-surface-hover" onclick={() => close(false)}><Plus size={14} strokeWidth={1.6} aria-hidden="true" />New company…</a>
      </div>
    </div>
  {/if}
</div>
