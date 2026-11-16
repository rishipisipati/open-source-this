<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api, unwrap, ApiError, type S } from '../lib/api/client';
  import PageHeader from '../lib/ui/PageHeader.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Modal from '../lib/ui/Modal.svelte';
  import Input from '../lib/ui/Input.svelte';
  import Tabs from '../lib/ui/Tabs.svelte';
  import Table from '../lib/ui/Table.svelte';
  import Combobox, { type ComboItem } from '../lib/ui/Combobox.svelte';
  import Select from '../lib/ui/Select.svelte';
  import Skeleton from '../lib/ui/Skeleton.svelte';
  import EmptyState from '../lib/ui/EmptyState.svelte';
  import ErrorPanel from '../lib/ui/ErrorPanel.svelte';
  import Avatar from '../lib/ui/Avatar.svelte';
  import Badge from '../lib/ui/Badge.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import { refs } from '../lib/stores/refs.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { layers } from '../lib/stores/layers.svelte';
  import { chrome } from '../lib/stores/chrome.svelte';
  import { router } from '../lib/router.svelte';
  import { isTyping, countryName } from '../lib/util';

  let listLoading = $state(true);
  let listError = $state(false);
  let filter = $state('');
  let tab = $state('members');
  let detail = $state<S['GroupDetail'] | null>(null);
  let detailError = $state(false);
  let members = $state<S['UserSummary'][] | null>(null);
  let memberTotal = $state(0);
  let cursors = $state<(string | undefined)[]>([undefined]);
  let nextCursor = $state<string | null>(null);
  let membersError = $state(false);
  let adding = $state<ComboItem[]>([]);
  let addBusy = $state(false);
  let removing = $state<S['UserSummary'] | null>(null);
  let assignId = $state('');
  let creating = $state(false);
  let newName = $state('');
  let newDesc = $state('');
  let newErr = $state<string | null>(null);
  let busy = $state(false);
  let addInput: HTMLInputElement | undefined = $state();
  let listEl: HTMLElement | undefined = $state();

  const groupId = $derived(router.route.name === 'groups' ? router.route.id : undefined);
  const groups = $derived(refs.groups.filter((g) => !filter || g.name.toLowerCase().includes(filter.toLowerCase())));

  async function loadList() {
    listLoading = true;
    listError = false;
    try {
      await Promise.all([refs.loadGroups(true), refs.loadApps()]);
    } catch {
      listError = true;
    } finally {
      listLoading = false;
    }
  }
  onMount(async () => {
    await loadList();
    if (!groupId && refs.groups[0]) router.go(`/groups/${refs.groups[0].id}`, { replace: true });
  });

  async function loadDetail(id: string) {
    detailError = false;
    detail = null;
    try {
      detail = await unwrap(api.GET('/api/v1/groups/{groupId}', { params: { path: { groupId: id } } }));
      chrome.crumb = detail.name;
    } catch {
      detailError = true;
    }
  }
  async function loadMembers(id: string, page = 0) {
    membersError = false;
    members = null;
    try {
      const r = await unwrap(api.GET('/api/v1/groups/{groupId}/members', { params: { path: { groupId: id }, query: { limit: 50, cursor: cursors[page] } } }));
      members = r.items;
      memberTotal = r.total;
      nextCursor = r.next_cursor;
      cursors = [...cursors.slice(0, page + 1), ...(r.next_cursor ? [r.next_cursor] : [])];
      pageIdx = page;
    } catch {
      membersError = true;
    }
  }
  let pageIdx = $state(0);
  $effect(() => {
    const id = groupId;
    if (!id) return;
    untrack(() => {
      cursors = [undefined];
      tab = 'members';
      void loadDetail(id);
      void loadMembers(id, 0);
    });
  });

  async function searchUsers(q: string): Promise<ComboItem[]> {
    const { data } = await api.GET('/api/v1/users', { params: { query: { q: q || undefined, limit: 20 } } });
    const have = new Set(members?.map((m) => m.id));
    return (data?.items ?? []).filter((u) => !have.has(u.id)).map((u) => ({ id: u.id, label: u.display_name, secondary: u.email }));
  }
  async function addMembers() {
    if (!detail || !adding.length) return;
    addBusy = true;
    try {
      const r = await unwrap(api.POST('/api/v1/groups/{groupId}/members', { params: { path: { groupId: detail.id } }, body: { user_ids: adding.map((a) => a.id) } }));
      toasts.success(`Added ${r.added} ${r.added === 1 ? 'person' : 'people'} to ${detail.name}.`);
      adding = [];
      detail.member_count = r.member_count;
      void loadMembers(detail.id, 0);
      refs.loadGroups(true).catch(() => {});
    } catch {
      toasts.error("Couldn't add members. Try again.");
    } finally {
      addBusy = false;
    }
  }
  async function removeMember() {
    if (!detail || !removing) return;
    const u = removing;
    busy = true;
    try {
      await unwrap(api.DELETE('/api/v1/groups/{groupId}/members/{userId}', { params: { path: { groupId: detail.id, userId: u.id } } }));
      removing = null;
      const gid = detail.id;
      toasts.success(`Removed ${u.display_name}.`, {
        label: 'Undo',
        run: async () => {
          await api.POST('/api/v1/groups/{groupId}/members', { params: { path: { groupId: gid } }, body: { user_ids: [u.id] } });
          if (groupId === gid) void loadMembers(gid, pageIdx);
          refs.loadGroups(true).catch(() => {});
        },
      });
      void loadMembers(detail.id, pageIdx);
      detail.member_count = Math.max(0, detail.member_count - 1);
      refs.loadGroups(true).catch(() => {});
    } catch {
      toasts.error(`Couldn't remove ${u.display_name}. Try again.`);
    } finally {
      busy = false;
    }
  }
  async function setApps(ids: string[], msg: string) {
    if (!detail) return;
    try {
      const r = await unwrap(api.PATCH('/api/v1/groups/{groupId}', { params: { path: { groupId: detail.id } }, body: { description: detail.description, app_ids: ids } }));
      detail = r;
      toasts.success(msg);
      refs.loadGroups(true).catch(() => {});
      refs.loadApps(true).catch(() => {});
    } catch {
      toasts.error("Couldn't update app assignments. Try again.");
    }
  }
  const unassigned = $derived(detail ? refs.apps.filter((a) => !detail!.apps.some((x) => x.id === a.id)) : []);

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!newName.trim()) {
      newErr = 'Give the group a name.';
      return;
    }
    busy = true;
    try {
      const g = await unwrap(api.POST('/api/v1/groups', { body: { name: newName.trim(), description: newDesc.trim() } as unknown as S['GroupCreate'] }));
      creating = false;
      toasts.success('Group created.');
      await refs.loadGroups(true);
      router.go(`/groups/${g.id}`);
    } catch (err) {
      newErr = err instanceof ApiError && err.status === 409 ? 'A group with that name already exists.' : null;
      if (!newErr) toasts.error("Couldn't create the group. Try again.");
    } finally {
      busy = false;
    }
  }
  function openNew() {
    newName = '';
    newDesc = '';
    newErr = null;
    creating = true;
  }
  function onkey(e: KeyboardEvent) {
    if (isTyping(e) || layers.any || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'a' && detail) {
      e.preventDefault();
      tab = 'members';
      setTimeout(() => addInput?.focus(), 0);
    } else if (e.key === 'n') {
      e.preventDefault();
      openNew();
    } else if (e.key === 'j' || e.key === 'k') {
      if (document.activeElement?.closest('table')) return;
      const i = groups.findIndex((g) => g.id === groupId);
      const n = groups[Math.max(0, Math.min(groups.length - 1, i + (e.key === 'j' ? 1 : -1)))];
      if (n) {
        e.preventDefault();
        router.go(`/groups/${n.id}`, { replace: true });
        setTimeout(() => listEl?.querySelector<HTMLElement>(`[data-gid="${n.id}"]`)?.focus(), 0);
      }
    }
  }
</script>

<svelte:window onkeydown={onkey} />
<PageHeader title="Groups" subtitle="Who belongs where, and what each group can open.">
  {#snippet actions()}<Button variant="primary" onclick={openNew}>New group</Button>{/snippet}
</PageHeader>

{#if listError}
  <div class="p-6"><ErrorPanel message="Couldn't load groups. Try again." onretry={loadList} /></div>
{:else if !listLoading && !refs.groups.length}
  <div class="p-6"><div class="card"><EmptyState message="No groups yet. Groups give people access to apps."><Button variant="primary" onclick={openNew}>New group</Button></EmptyState></div></div>
{:else}
  <div class="flex flex-col gap-5 p-6 md:flex-row">
    <aside class="card w-full shrink-0 self-start md:w-[320px]" aria-label="Group list">
      <div class="border-b border-border p-3">
        <label for="group-filter" class="sr-only">Filter groups</label>
        <div class="relative">
          <Icon name="search" size={14} class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-muted" />
          <input id="group-filter" data-page-search class="field pl-8" placeholder="Filter groups" bind:value={filter} />
          {#if !filter}<kbd class="kbd pointer-events-none absolute right-2 top-1/2 -translate-y-1/2">/</kbd>{/if}
        </div>
      </div>
      {#if listLoading && !refs.groups.length}
        <div class="space-y-2 p-3" aria-busy="true">{#each Array(6) as _, i (i)}<Skeleton class="h-8 w-full" />{/each}<p class="sr-only">Loading groups</p></div>
      {:else}
        <ul bind:this={listEl} class="max-h-[60vh] overflow-y-auto p-1.5">
          {#each groups as g (g.id)}
            <li>
              <a
                href="/groups/{g.id}"
                data-gid={g.id}
                aria-current={g.id === groupId ? 'page' : undefined}
                class="flex h-9 items-center gap-2 rounded-sm px-3 text-sm {g.id === groupId ? 'bg-accent-soft font-semibold' : 'hover:bg-sunken'}"
                onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); router.go(`/groups/${g.id}`); setTimeout(() => document.getElementById('group-detail-title')?.focus(), 0); } }}
              >
                <span class="min-w-0 flex-1 truncate">{g.name}</span>
                <span class="tabular text-xs text-muted">{g.member_count}</span>
              </a>
            </li>
          {:else}
            <li class="px-3 py-4 text-sm text-muted">No groups match “{filter}”.</li>
          {/each}
        </ul>
      {/if}
    </aside>

    <section class="card min-w-0 flex-1" aria-labelledby="group-detail-title">
      {#if detailError}
        <div class="p-5"><h2 id="group-detail-title" class="sr-only">Group</h2><ErrorPanel message="Couldn't load this group. Try again." onretry={() => groupId && loadDetail(groupId)} /></div>
      {:else if !detail}
        <div class="space-y-3 p-5" aria-busy="true"><h2 id="group-detail-title" class="sr-only">Loading group</h2><Skeleton class="h-6 w-48" /><Skeleton class="h-4 w-80" /><Skeleton class="h-40 w-full" /></div>
      {:else}
        <div class="px-5 pb-3 pt-5">
          <h2 id="group-detail-title" tabindex="-1" class="text-xl font-semibold outline-none">{detail.name}</h2>
          <p class="text-sm text-muted">{detail.description || 'No description.'} · {detail.member_count} members · {detail.apps.length} apps</p>
        </div>
        <Tabs label="Group sections" idPrefix="grp" bind:active={tab} tabs={[{ id: 'members', label: `Members (${detail.member_count})` }, { id: 'apps', label: `Apps (${detail.apps.length})` }]} />
        {#if tab === 'members'}
          <div role="tabpanel" id="grp-panel-members" aria-labelledby="grp-tab-members">
            <div class="flex items-end gap-2 p-4">
              <Combobox id="add-members" label="Add members" multiple source={searchUsers} bind:selected={adding} bind:inputEl={addInput} placeholder="Search people to add" class="flex-1" />
              <Button variant="primary" onclick={addMembers} loading={addBusy} disabled={!adding.length} disabledReason="Pick people to add first">Add{adding.length ? ` ${adding.length}` : ''}</Button>
            </div>
            {#if membersError}
              <div class="p-4"><ErrorPanel message="Couldn't load members. Try again." onretry={() => loadMembers(detail!.id, pageIdx)} /></div>
            {:else if members && !members.length}
              <EmptyState message="No members. Add people to give them this group's apps." />
            {:else}
              <Table
                label="Members of {detail.name}"
                loading={!members}
                loadingLabel="Loading members"
                rows={members ?? []}
                rowKey={(r) => r.id}
                columns={[
                  { key: 'name', label: 'Name', class: 'w-[45%]' },
                  { key: 'country', label: 'Country', class: 'max-[900px]:hidden' },
                  { key: 'status', label: 'Status' },
                  { key: 'remove', label: 'Remove', sr: true, align: 'right', class: 'w-[110px]' },
                ]}
              >
                {#snippet cell(r, k)}
                  {#if k === 'name'}
                    <span class="flex items-center gap-2"><Avatar name={r.display_name} size={24} /><a href="/people?user={r.id}" class="truncate hover:underline">{r.display_name}</a><span class="truncate text-xs text-muted">{r.email}</span></span>
                  {:else if k === 'country'}{countryName(r.country)}
                  {:else if k === 'status'}<Badge tone={r.status === 'active' ? 'success' : 'danger'}>{r.status === 'active' ? 'Active' : 'Suspended'}</Badge>
                  {:else}<Button size="sm" variant="ghost" onclick={() => (removing = r)} aria-label="Remove {r.display_name} from {detail!.name}">Remove</Button>{/if}
                {/snippet}
              </Table>
              {#if members}
                <div class="flex items-center justify-between px-4 py-3 text-xs text-muted">
                  <span>Showing {members.length ? pageIdx * 50 + 1 : 0}-{pageIdx * 50 + members.length} of {memberTotal}</span>
                  <span class="flex gap-2">
                    <Button size="sm" disabled={pageIdx === 0} onclick={() => loadMembers(detail!.id, pageIdx - 1)}>Prev</Button>
                    <Button size="sm" disabled={!nextCursor} onclick={() => loadMembers(detail!.id, pageIdx + 1)}>Next</Button>
                  </span>
                </div>
              {/if}
            {/if}
          </div>
        {:else}
          <div role="tabpanel" id="grp-panel-apps" aria-labelledby="grp-tab-apps" class="p-4">
            <div class="mb-4 flex items-end gap-2">
              <Select id="assign-app" label="Assign app" class="flex-1" bind:value={assignId} options={[{ value: '', label: unassigned.length ? 'Choose an app…' : 'All apps assigned' }, ...unassigned.map((a) => ({ value: a.id, label: a.display_name }))]} />
              <Button variant="primary" disabled={!assignId} disabledReason="Choose an app first" onclick={() => { const id = assignId; assignId = ''; void setApps([...detail!.apps.map((a) => a.id), id], `Assigned ${refs.appName(id)} to ${detail!.name}.`); }}>Assign</Button>
            </div>
            {#if !detail.apps.length}
              <EmptyState message="No apps assigned. Members can't reach any app through this group." />
            {:else}
              <ul class="divide-y divide-border rounded-md border border-border">
                {#each detail.apps as a (a.id)}
                  <li class="flex h-11 items-center gap-3 px-3 text-sm">
                    <Icon name="apps" class="text-muted" />
                    <span class="flex-1">{a.display_name}</span>
                    <Button size="sm" variant="ghost" onclick={() => setApps(detail!.apps.filter((x) => x.id !== a.id).map((x) => x.id), `Unassigned ${a.display_name}.`)} aria-label="Unassign {a.display_name}">Unassign</Button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/if}
      {/if}
    </section>
  </div>
{/if}

{#if removing && detail}
  <Modal title="Remove {removing.display_name}?" alert initial="[data-safe]" onclose={() => (removing = null)}>
    <p>Remove {removing.display_name} from {detail.name}? They lose access to apps assigned only through this group.</p>
    {#snippet footer()}
      <Button data-safe onclick={() => (removing = null)}>Cancel</Button>
      <Button variant="danger-solid" loading={busy} onclick={removeMember}>Remove</Button>
    {/snippet}
  </Modal>
{/if}

{#if creating}
  <Modal title="New group" onclose={() => (creating = false)}>
    <form id="new-group" class="space-y-3" onsubmit={create}>
      <Input id="ng-name" label="Name" bind:value={newName} error={newErr} maxlength={80} required />
      <Input id="ng-desc" label="Description" help="Optional." bind:value={newDesc} maxlength={500} />
    </form>
    {#snippet footer()}
      <Button onclick={() => (creating = false)}>Cancel</Button>
      <Button variant="primary" type="submit" form="new-group" loading={busy}>Create group</Button>
    {/snippet}
  </Modal>
{/if}
