<script lang="ts">
  import { onMount } from 'svelte';
  import { api, reason, unwrap } from '../lib/api/client';
  import type { CaseList, CaseSummary } from '../lib/api/types';
  import { router } from '../lib/router.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import Table from '../lib/components/Table.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import SlaClock from '../lib/components/SlaClock.svelte';
  import RecommendationText from '../lib/components/RecommendationText.svelte';
  import NewRequest from './NewRequest.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import { CASE_STATUS, URGENCY } from '../lib/labels';

  type Tab = 'open' | 'with_physician' | 'waiting_on_info' | 'decided';
  const TABS: { value: Tab; label: string }[] = [
    { value: 'open', label: 'Open' },
    { value: 'with_physician', label: 'With physician' },
    { value: 'waiting_on_info', label: 'Waiting on information' },
    { value: 'decided', label: 'Decided' },
  ];
  const PAGE = 50;

  function readTab(): Tab {
    const t = router.query.get('status');
    return TABS.some((x) => x.value === t) ? (t as Tab) : 'open';
  }

  let tab = $state<Tab>(readTab());
  let q = $state(router.query.get('q') ?? '');
  let sort = $state<Sort>({ key: 'due', dir: router.query.get('sort') === '-due_at' ? 'descending' : 'ascending' });
  let data = $state<CaseList | null>(null);
  let items = $state<CaseSummary[]>([]);
  let loading = $state(true);
  let more = $state(false);
  let error = $state<string | null>(null);
  let loadedAt = $state(Date.now());
  let selected = $state<number | null>(null);
  let creating = $state(false);
  let searchEl: HTMLInputElement | null = $state(null);
  let seq = 0;

  const columns: Column<CaseSummary>[] = [
    { key: 'due', label: 'Due', sortable: true },
    { key: 'member', label: 'Member' },
    { key: 'service', label: 'Service' },
    { key: 'dx', label: 'Diagnosis' },
    { key: 'urgency', label: 'Urgency' },
    { key: 'rec', label: 'Recommendation' },
    { key: 'status', label: 'Status' },
  ];

  const query = $derived(q.trim());
  const filtered = $derived(query.length > 0);

  async function load(append = false) {
    const my = ++seq;
    if (append) more = true;
    else loading = true;
    error = null;
    try {
      const res = await unwrap(
        api.GET('/api/cases', {
          params: {
            query: {
              status: tab,
              q: query || undefined,
              sort: sort?.dir === 'descending' ? '-due_at' : 'due_at',
              limit: PAGE,
              offset: append ? items.length : 0,
            },
          },
        }),
      );
      if (my !== seq) return;
      data = res;
      loadedAt = Date.now();
      items = append ? [...items, ...res.items] : res.items;
    } catch (e) {
      if (my === seq) error = reason(e);
    } finally {
      if (my === seq) {
        loading = false;
        more = false;
      }
    }
  }

  function sync() {
    router.setQuery({ status: tab === 'open' ? null : tab, q: query || null, sort: sort?.dir === 'descending' ? '-due_at' : null });
    void load();
  }

  let qTimer: ReturnType<typeof setTimeout> | undefined;
  function onSearch() {
    clearTimeout(qTimer);
    qTimer = setTimeout(sync, 250);
  }

  function open(c: CaseSummary) {
    router.go(`/cases/${c.id}`);
  }

  function clearFilter() {
    q = '';
    sync();
  }

  function switchTab(step: number) {
    const i = TABS.findIndex((t) => t.value === tab);
    const next = TABS[(i + step + TABS.length) % TABS.length];
    if (next) {
      tab = next.value;
      sync();
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || creating) return;
    if (isTyping(e)) {
      if (e.key === 'Escape' && e.target === searchEl) searchEl?.blur();
      return;
    }
    if (document.querySelector('[aria-modal="true"]')) return;
    const onRow = (e.target as HTMLElement).closest?.('tr[data-row]');
    if (e.key === 'n') {
      e.preventDefault();
      creating = true;
    } else if (e.key === '/') {
      e.preventDefault();
      searchEl?.focus();
    } else if (e.key === '[' || e.key === ']') {
      e.preventDefault();
      switchTab(e.key === ']' ? 1 : -1);
    } else if ((e.key === 'j' || e.key === 'k') && !onRow) {
      e.preventDefault();
      document.querySelector<HTMLElement>('tbody tr[data-row]')?.focus();
    }
  }

  onMount(() => {
    void load();
  });

  const counts = $derived(data?.counts);
</script>

<svelte:window {onkeydown} />

<div class="min-h-0 flex-1 overflow-y-auto">
  <div class="mx-auto flex max-w-[1280px] flex-col gap-4 px-6 py-5">
    <div class="flex items-center justify-between gap-4">
      <h1 class="text-xl font-semibold">Worklist</h1>
      <Button variant="primary" onclick={() => (creating = true)}>New request <Kbd>n</Kbd></Button>
    </div>

    <div class="flex flex-wrap items-end gap-4">
      <Segmented label="Status" options={TABS} bind:value={tab} onchange={sync}>
        {#snippet item(o)}
          {o.label}{#if counts}<span class="num text-ink-3">{counts[o.value]}</span>{/if}
        {/snippet}
      </Segmented>
      <Input
        label="Member ID or code"
        type="search"
        class="w-64"
        bind:value={q}
        bind:el={searchEl}
        oninput={onSearch}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            clearTimeout(qTimer);
            sync();
          }
        }}
        autocomplete="off"
        spellcheck="false"
      />
    </div>

    {#if error}
      <ErrorState message="The worklist didn't load." onretry={() => load()} />
    {:else if !loading && items.length === 0}
      {#if filtered}
        <EmptyState message="No requests match this filter.">
          {#snippet action()}<Button onclick={clearFilter}>Clear filter</Button>{/snippet}
        </EmptyState>
      {:else if tab === 'open'}
        <EmptyState message="No open requests. Start one with New request." />
      {:else}
        <EmptyState message="No requests match this filter." />
      {/if}
    {:else}
      <div class="u-card overflow-hidden">
        <Table
          caption="Requests ordered by deadline"
          {columns}
          rows={items}
          key={(r) => r.id}
          bind:sort
          manualSort
          onsort={sync}
          {loading}
          skeleton={10}
          onrowclick={open}
          onrowfocus={(r) => (selected = r.id)}
          {selected}
        >
          {#snippet row(c)}
            <td>
              {#if data}<SlaClock sla={c.sla} asOf={data.as_of} {loadedAt} />{/if}
            </td>
            <td class="num whitespace-nowrap">{c.member.member_id} <span class="font-sans text-ink-2">{c.member.age} {c.member.sex}</span></td>
            <td class="max-w-[360px]">
              <span class="flex items-baseline gap-2"><span class="truncate">{c.service_name}</span><span class="num shrink-0 text-ink-2">{c.cpt_codes.join(', ')}</span></span>
            </td>
            <td class="num text-ink-2">{c.icd10_codes.join(', ')}</td>
            <td class={c.urgency === 'expedited' ? 'font-medium text-sla-soon' : 'text-ink-2'}>{URGENCY[c.urgency]}</td>
            <td><RecommendationText value={c.recommendation} /></td>
            <td class="whitespace-nowrap text-ink-2">{CASE_STATUS[c.status]}</td>
          {/snippet}
        </Table>
      </div>
      {#if data && !loading && items.length < data.total}
        <div class="flex items-center justify-center gap-3 text-xs text-ink-2">
          <span class="num">{items.length} of {data.total}</span>
          <Button size="sm" loading={more} onclick={() => load(true)}>Show more</Button>
        </div>
      {/if}
    {/if}
  </div>
</div>

<NewRequest open={creating} onclose={() => (creating = false)} />
