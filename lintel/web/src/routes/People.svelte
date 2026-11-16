<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, type S } from '../lib/api/client';
  import PageHeader from '../lib/ui/PageHeader.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Table from '../lib/ui/Table.svelte';
  import Select from '../lib/ui/Select.svelte';
  import Modal from '../lib/ui/Modal.svelte';
  import Input from '../lib/ui/Input.svelte';
  import Badge from '../lib/ui/Badge.svelte';
  import Avatar from '../lib/ui/Avatar.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import EmptyState from '../lib/ui/EmptyState.svelte';
  import ErrorPanel from '../lib/ui/ErrorPanel.svelte';
  import PersonDrawer from './PersonDrawer.svelte';
  import { refs } from '../lib/stores/refs.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { layers } from '../lib/stores/layers.svelte';
  import { ui } from '../lib/stores/palette.svelte';
  import { router } from '../lib/router.svelte';
  import { debounce, relTime, isTyping, countryName, COUNTRIES } from '../lib/util';

  let q = $state('');
  let group = $state('');
  let status = $state('');
  let rows = $state<S['UserSummary'][]>([]);
  let total = $state(0);
  let loading = $state(true);
  let error = $state(false);
  let cursors = $state<(string | undefined)[]>([undefined]);
  let page = $state(0);
  let nextCursor = $state<string | null>(null);
  let seq = 0;

  let creating = $state(false);
  let form = $state({ display_name: '', email: '', department: '', country: 'US', password: '', group: '' });
  let errs = $state<Record<string, string | null>>({});
  let busy = $state(false);

  const openId = $derived(router.query.get('user'));
  const filtered = $derived(!!(q || group || status));

  async function load(p = 0) {
    const my = ++seq;
    loading = true;
    error = false;
    try {
      const r = await unwrap(
        api.GET('/api/v1/users', { params: { query: { q: q || undefined, group_id: group || undefined, status: (status || undefined) as S['UserStatus'] | undefined, limit: 50, cursor: cursors[p] } } }),
      );
      if (my !== seq) return;
      rows = r.items;
      total = r.total;
      nextCursor = r.next_cursor;
      page = p;
      cursors = [...cursors.slice(0, p + 1), ...(r.next_cursor ? [r.next_cursor] : [])];
    } catch {
      if (my === seq) error = true;
    } finally {
      if (my === seq) loading = false;
    }
  }
  function reset() {
    cursors = [undefined];
    void load(0);
  }
  const searchSoon = debounce(reset, 200);
  onMount(() => {
    refs.loadGroups().catch(() => {});
    reset();
    if (ui.take('new-person')) openNew();
  });

  function clear() {
    q = '';
    group = '';
    status = '';
    reset();
  }
  function openNew() {
    form = { display_name: '', email: '', department: '', country: 'US', password: '', group: '' };
    errs = {};
    creating = true;
  }
  async function create(e: SubmitEvent) {
    e.preventDefault();
    errs = {};
    if (!form.display_name.trim()) errs.display_name = 'Enter the person’s name.';
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(form.email.trim())) errs.email = 'Enter an email address like name@company.com.';
    if (!form.department.trim()) errs.department = 'Enter a department.';
    if (form.password && form.password.length < 12) errs.password = 'Use at least 12 characters, or leave it empty.';
    if (Object.values(errs).some(Boolean)) return;
    busy = true;
    try {
      const u = await unwrap(
        api.POST('/api/v1/users', {
          body: {
            display_name: form.display_name.trim(),
            email: form.email.trim(),
            department: form.department.trim(),
            country: form.country,
            password: form.password || undefined,
            group_ids: form.group ? [form.group] : undefined,
          },
        }),
      );
      creating = false;
      toasts.success('Person created.');
      reset();
      router.setQuery({ user: u.id });
    } catch (err) {
      if (err instanceof ApiError && err.status === 409) errs.email = 'That email is already in the directory.';
      else if (err instanceof ApiError && err.problem.errors) {
        for (const [k, v] of Object.entries(err.problem.errors)) errs[k] = k === 'email' ? 'Enter an email address like name@company.com.' : v;
      } else toasts.error("Couldn't create the person. Try again.");
    } finally {
      busy = false;
    }
  }
  function onkey(e: KeyboardEvent) {
    if (e.key === 'n' && !isTyping(e) && !layers.any && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      openNew();
    }
  }
  const FACTOR_TONE = { webauthn: 'info', totp: 'neutral' } as const;
</script>

<svelte:window onkeydown={onkey} />
<PageHeader title="People" subtitle="Everyone in the directory, their groups and the factors they've enrolled.">
  {#snippet actions()}<Button variant="primary" onclick={openNew}>New person</Button>{/snippet}
</PageHeader>

<div class="p-6">
  <div class="mb-4 flex flex-wrap items-end gap-3">
    <div class="relative w-full max-w-xs">
      <label for="people-search" class="sr-only">Search people</label>
      <Icon name="search" size={14} class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-muted" />
      <input id="people-search" type="search" data-page-search class="field pl-8" placeholder="Search name or email" bind:value={q} oninput={searchSoon} />
      {#if !q}<kbd class="kbd pointer-events-none absolute right-2 top-1/2 -translate-y-1/2">/</kbd>{/if}
    </div>
    <Select id="people-group" label="Group" hideLabel class="w-48" bind:value={group} onchange={reset} options={[{ value: '', label: 'All groups' }, ...refs.groups.map((g) => ({ value: g.id, label: g.name }))]} />
    <Select id="people-status" label="Status" hideLabel class="w-40" bind:value={status} onchange={reset} options={[{ value: '', label: 'All statuses' }, { value: 'active', label: 'Active' }, { value: 'suspended', label: 'Suspended' }]} />
    <p class="ml-auto text-sm text-muted" aria-live="polite">{loading ? '' : `${total} ${total === 1 ? 'person' : 'people'}`}</p>
  </div>

  {#if error}
    <ErrorPanel message="Couldn't load people. Try again." onretry={() => load(page)} />
  {:else if !loading && !rows.length}
    <div class="card">
      {#if filtered}
        <EmptyState message="No one matches these filters."><Button onclick={clear}>Clear filters</Button></EmptyState>
      {:else}
        <EmptyState message="No one in the directory yet. Add the first person or start Lintel with seed data."><Button variant="primary" onclick={openNew}>New person</Button></EmptyState>
      {/if}
    </div>
  {:else}
    <div class="card overflow-hidden">
      <Table
        label="People"
        keyboard
        {loading}
        loadingLabel="Loading people"
        {rows}
        rowKey={(r) => r.id}
        activeKey={openId}
        onopen={(r) => router.setQuery({ user: r.id })}
        columns={[
          { key: 'name', label: 'Name', class: 'w-[30%]' },
          { key: 'dept', label: 'Department' },
          { key: 'country', label: 'Country', class: 'max-[900px]:hidden' },
          { key: 'factors', label: 'Factors' },
          { key: 'status', label: 'Status' },
          { key: 'last', label: 'Last sign-in', class: 'max-[900px]:hidden' },
        ]}
      >
        {#snippet cell(r, k)}
          {#if k === 'name'}
            <span class="flex min-w-0 items-center gap-2">
              <Avatar name={r.display_name} size={24} />
              <span class="min-w-0">
                <button type="button" class="block truncate text-left font-medium hover:underline" onclick={() => router.setQuery({ user: r.id })}>{r.display_name}</button>
                <span class="block truncate text-xs text-muted">{r.email}</span>
              </span>
            </span>
          {:else if k === 'dept'}{r.department}
          {:else if k === 'country'}<span title={countryName(r.country)}>{r.country}</span>
          {:else if k === 'factors'}
            <span class="flex gap-1">
              {#each r.factors as f (f)}<Badge tone={FACTOR_TONE[f]} mono>{f}</Badge>{:else}<Badge tone="warn" mono>none</Badge>{/each}
            </span>
          {:else if k === 'status'}<Badge tone={r.status === 'active' ? 'success' : 'danger'}>{r.status === 'active' ? 'Active' : 'Suspended'}</Badge>
          {:else}<span class="text-muted">{relTime(r.last_signin_at)}</span>{/if}
        {/snippet}
      </Table>
      <div class="flex items-center justify-between border-t border-border px-4 py-3 text-xs text-muted">
        <span>Showing {rows.length ? page * 50 + 1 : 0}-{page * 50 + rows.length} of {total}</span>
        <span class="flex gap-2">
          <Button size="sm" disabled={page === 0} onclick={() => load(page - 1)}>Prev</Button>
          <Button size="sm" disabled={!nextCursor} onclick={() => load(page + 1)}>Next</Button>
        </span>
      </div>
    </div>
  {/if}
</div>

{#if openId}
  {#key openId}
    <PersonDrawer id={openId} onclose={() => router.setQuery({ user: null })} onchanged={() => load(page)} />
  {/key}
{/if}

{#if creating}
  <Modal title="New person" onclose={() => (creating = false)}>
    <form id="new-person" class="grid grid-cols-2 gap-3" onsubmit={create} novalidate>
      <Input id="np-name" class="col-span-2" label="Name" bind:value={form.display_name} error={errs.display_name} maxlength={120} required />
      <Input id="np-email" class="col-span-2" label="Email" type="email" bind:value={form.email} error={errs.email} required />
      <Input id="np-dept" label="Department" bind:value={form.department} error={errs.department} maxlength={80} />
      <Select id="np-country" label="Country" bind:value={form.country} options={COUNTRIES.map((c) => ({ value: c.code, label: c.name }))} />
      <Select id="np-group" class="col-span-2" label="Group" help="Optional. You can add more groups later." bind:value={form.group} options={[{ value: '', label: 'No group' }, ...refs.groups.map((g) => ({ value: g.id, label: g.name }))]} />
      <Input id="np-password" class="col-span-2" label="Initial password" type="password" autocomplete="new-password" help="Optional, at least 12 characters. Without one, this person can't sign in yet." bind:value={form.password} error={errs.password} />
    </form>
    {#snippet footer()}
      <Button onclick={() => (creating = false)}>Cancel</Button>
      <Button variant="primary" type="submit" form="new-person" loading={busy}>Create person</Button>
    {/snippet}
  </Modal>
{/if}
