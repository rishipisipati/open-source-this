<script lang="ts">
  import { onMount } from 'svelte';
  import { api, reason, unwrap } from '../lib/api/client';
  import type { AuditAction, AuditEntry, UserRef } from '../lib/api/types';
  import { router, link } from '../lib/router.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { AUDIT_ACTION, ROLE } from '../lib/labels';
  import { dateTime } from '../lib/format';
  import Table from '../lib/components/Table.svelte';
  import Select from '../lib/components/Select.svelte';
  import Input from '../lib/components/Input.svelte';
  import Button from '../lib/components/Button.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import type { Column } from '../lib/components/table';

  const q = router.query;
  let action = $state(q.get('action') ?? '');
  let actor = $state(q.get('actor_id') ?? '');
  let member = $state(q.get('member_id') ?? '');
  let from = $state(q.get('from') ?? '');
  let to = $state(q.get('to') ?? '');

  let items = $state<AuditEntry[]>([]);
  let cursor = $state<string | null>(null);
  let loading = $state(true);
  let older = $state(false);
  let error = $state<string | null>(null);
  let users = $state<UserRef[]>([]);
  let open = $state<AuditEntry | null>(null);
  let selected = $state<number | null>(null);
  let memberEl: HTMLInputElement | null = $state(null);
  let seq = 0;

  const memberOk = $derived(member.trim() === '' || /^M-\d{6}$/.test(member.trim()));
  const filtered = $derived(Boolean(action || actor || member.trim() || from || to));

  const columns: Column<AuditEntry>[] = [
    { key: 'at', label: 'Time' },
    { key: 'user', label: 'User' },
    { key: 'role', label: 'Role' },
    { key: 'action', label: 'Action' },
    { key: 'case', label: 'Case' },
    { key: 'detail', label: 'Detail' },
  ];

  async function load(more = false) {
    if (!memberOk) return;
    const my = ++seq;
    if (more) older = true;
    else loading = true;
    error = null;
    try {
      const r = await unwrap(
        api.GET('/api/audit', {
          params: {
            query: {
              action: (action || undefined) as AuditAction | undefined,
              actor_id: actor ? Number(actor) : undefined,
              member_id: member.trim() || undefined,
              from: from || undefined,
              to: to || undefined,
              cursor: more ? (cursor ?? undefined) : undefined,
              limit: 50,
            },
          },
        }),
      );
      if (my !== seq) return;
      items = more ? [...items, ...r.items] : r.items;
      cursor = r.next_cursor;
    } catch (e) {
      if (my === seq) error = reason(e);
    } finally {
      if (my === seq) {
        loading = false;
        older = false;
      }
    }
  }

  function apply() {
    router.setQuery({ action, actor_id: actor, member_id: memberOk ? member.trim() : null, from, to });
    void load();
  }
  let timer: ReturnType<typeof setTimeout> | undefined;
  function applySoon() {
    clearTimeout(timer);
    timer = setTimeout(apply, 300);
  }
  function clear() {
    action = actor = member = from = to = '';
    apply();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || open) return;
    if (document.querySelector('[aria-modal="true"]')) return;
    if (e.key === '/') {
      e.preventDefault();
      memberEl?.focus();
    } else if ((e.key === 'j' || e.key === 'k') && !(e.target as HTMLElement).closest?.('tr[data-row]')) {
      e.preventDefault();
      document.querySelector<HTMLElement>('tbody tr[data-row]')?.focus();
    }
  }

  function fmtVal(v: unknown): string {
    if (v == null) return '–';
    if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') return String(v).replace(/_/g, ' ');
    return JSON.stringify(v);
  }
  function keysOf(e: AuditEntry): string[] {
    return [...new Set([...Object.keys(e.before ?? {}), ...Object.keys(e.after ?? {})])];
  }

  onMount(() => {
    void load();
    unwrap(api.GET('/api/users'))
      .then((u) => (users = u))
      .catch(() => (users = []));
  });
</script>

<svelte:window {onkeydown} />

<div class="min-h-0 flex-1 overflow-y-auto">
  <div class="mx-auto flex max-w-[1280px] flex-col gap-4 px-6 py-5">
    <h1 class="text-xl font-semibold">Audit log</h1>
    <div class="flex flex-wrap items-end gap-3" role="search" aria-label="Filter audit entries">
      <Select
        label="Action"
        class="w-48"
        options={[{ value: '', label: 'All actions' }, ...Object.entries(AUDIT_ACTION).map(([value, label]) => ({ value, label }))]}
        bind:value={action}
        onchange={apply}
      />
      <Select
        label="User"
        class="w-48"
        options={[{ value: '', label: 'All users' }, ...users.map((u) => ({ value: String(u.id), label: `${u.name} (${ROLE[u.role]})` }))]}
        bind:value={actor}
        onchange={apply}
      />
      <Input
        label="Member ID"
        class="w-40"
        bind:value={member}
        bind:el={memberEl}
        oninput={applySoon}
        error={memberOk ? null : 'Enter a member ID like M-482913.'}
        autocomplete="off"
        spellcheck="false"
      />
      <Input label="From" type="date" class="w-40" bind:value={from} onchange={apply} />
      <Input label="To" type="date" class="w-40" bind:value={to} onchange={apply} />
      {#if filtered}<Button variant="ghost" onclick={clear}>Clear filters</Button>{/if}
    </div>

    {#if error}
      <ErrorState message="The audit log didn't load." onretry={() => load()} />
    {:else if !loading && items.length === 0}
      {#if filtered}
        <EmptyState message="No entries match these filters.">
          {#snippet action()}<Button onclick={clear}>Clear filters</Button>{/snippet}
        </EmptyState>
      {:else}
        <EmptyState message="No entries yet." />
      {/if}
    {:else}
      <div class="u-card overflow-hidden">
        <Table
          caption="Audit entries, newest first"
          {columns}
          rows={items}
          key={(r) => r.id}
          {loading}
          skeleton={10}
          onrowclick={(r) => (open = r)}
          onrowfocus={(r) => (selected = r.id)}
          {selected}
        >
          {#snippet row(e)}
            <td class="num whitespace-nowrap text-ink-2">{dateTime(e.at)}</td>
            <td class="whitespace-nowrap">{e.actor.name}</td>
            <td class="text-ink-2">{ROLE[e.actor.role]}</td>
            <td class="whitespace-nowrap">{AUDIT_ACTION[e.action]}</td>
            <td class="num whitespace-nowrap">{e.member_id ?? (e.policy_id ? `Policy ${e.policy_id}` : '–')}</td>
            <td class="max-w-[420px]"><span class="block truncate text-ink-2">{e.summary}</span></td>
          {/snippet}
        </Table>
      </div>
      {#if cursor && !loading}
        <div class="flex justify-center">
          <Button loading={older} onclick={() => load(true)}>Load older entries</Button>
        </div>
      {/if}
    {/if}
  </div>
</div>

<Drawer open={open != null} title={open ? AUDIT_ACTION[open.action] : ''} onclose={() => (open = null)}>
  {#snippet subtitle()}
    {#if open}<p class="text-xs text-ink-2">{dateTime(open.at)} · {open.actor.name}, {ROLE[open.actor.role]}</p>{/if}
  {/snippet}
  {#if open}
    <dl class="grid grid-cols-[120px_1fr] gap-x-3 gap-y-2 text-sm">
      <dt class="text-ink-2">Detail</dt>
      <dd>{open.summary}</dd>
      {#if open.case_id}
        <dt class="text-ink-2">Case</dt>
        <dd><a href="/cases/{open.case_id}" onclick={link} class="num text-accent-ink underline underline-offset-2">{open.member_id ?? open.case_id}</a></dd>
      {/if}
      {#if open.criterion_key}
        <dt class="text-ink-2">Criterion</dt>
        <dd class="num">{open.criterion_key}</dd>
      {/if}
      {#if open.note}
        <dt class="text-ink-2">{open.action === 'denied' ? 'Rationale' : open.action === 'override_set' ? 'Reason' : 'Note'}</dt>
        <dd class="whitespace-pre-wrap">{open.note}</dd>
      {/if}
    </dl>
    {#if keysOf(open).length}
      <table class="u-table mt-5">
        <caption class="mb-1 text-left text-xs font-semibold text-ink-2">Before and after</caption>
        <thead><tr><th scope="col">Field</th><th scope="col">Before</th><th scope="col">After</th></tr></thead>
        <tbody>
          {#each keysOf(open) as k (k)}
            <tr>
              <td class="num text-ink-2">{k}</td>
              <td>{fmtVal(open.before?.[k])}</td>
              <td>{fmtVal(open.after?.[k])}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  {/if}
</Drawer>
