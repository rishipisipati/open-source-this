<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, type S } from '../lib/api/client';
  import Drawer from '../lib/ui/Drawer.svelte';
  import Tabs from '../lib/ui/Tabs.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Input from '../lib/ui/Input.svelte';
  import Select from '../lib/ui/Select.svelte';
  import Switch from '../lib/ui/Switch.svelte';
  import Modal from '../lib/ui/Modal.svelte';
  import Badge from '../lib/ui/Badge.svelte';
  import Avatar from '../lib/ui/Avatar.svelte';
  import Skeleton from '../lib/ui/Skeleton.svelte';
  import ErrorPanel from '../lib/ui/ErrorPanel.svelte';
  import OutcomeChip from '../lib/ui/OutcomeChip.svelte';
  import Trace from '../lib/ui/Trace.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import { refs } from '../lib/stores/refs.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { COUNTRIES, fmtTime, REASON_TEXT } from '../lib/util';

  let { id, onclose, onchanged }: { id: string; onclose: () => void; onchanged: () => void } = $props();

  let user = $state<S['UserDetail'] | null>(null);
  let error = $state<string | null>(null);
  let tab = $state('profile');
  let form = $state({ display_name: '', email: '', department: '', country: 'US', is_admin: false });
  let formErr = $state<Record<string, string | null>>({});
  let saving = $state(false);
  let suspendOpen = $state(false);
  let addGroup = $state('');

  let access = $state<S['UserAccess'] | null>(null);
  let accessErr = $state(false);
  let whyFor = $state<string | null>(null);
  let whyResult = $state<S['SimulateResponse'] | null>(null);
  let whyErr = $state(false);

  let events = $state<S['AuditEvent'][] | null>(null);
  let eventsErr = $state(false);
  let openTrace = $state<string | null>(null);

  async function load() {
    error = null;
    try {
      const u = await unwrap(api.GET('/api/v1/users/{userId}', { params: { path: { userId: id } } }));
      user = u;
      resetForm();
    } catch (e) {
      error = e instanceof ApiError && e.status === 404 ? 'This person is no longer in the directory.' : "Couldn't load this person. Try again.";
    }
  }
  function resetForm() {
    if (!user) return;
    form = { display_name: user.display_name, email: user.email, department: user.department, country: user.country, is_admin: user.is_admin };
    formErr = {};
  }
  onMount(() => {
    void load();
    refs.loadGroups().catch(() => {});
    refs.loadZones().catch(() => {});
  });

  $effect(() => {
    if (tab === 'apps' && !access && !accessErr) void loadAccess();
    if (tab === 'activity' && !events && !eventsErr) void loadEvents();
  });
  async function loadAccess() {
    accessErr = false;
    try {
      access = await unwrap(api.GET('/api/v1/users/{userId}/access', { params: { path: { userId: id } } }));
    } catch {
      accessErr = true;
    }
  }
  async function loadEvents() {
    eventsErr = false;
    try {
      events = (await unwrap(api.GET('/api/v1/audit-events', { params: { query: { user_id: id, limit: 25 } } }))).items;
    } catch {
      eventsErr = true;
    }
  }

  async function patch(body: S['UserPatch'], msg: string, undo?: S['UserPatch']) {
    try {
      const u = await unwrap(api.PATCH('/api/v1/users/{userId}', { params: { path: { userId: id } }, body }));
      user = u;
      resetForm();
      onchanged();
      toasts.success(msg, undo ? { label: 'Undo', run: () => void patch(undo, 'Change undone.') } : undefined);
      access = null;
      return true;
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) formErr.email = 'That email is already in the directory.';
      else if (e instanceof ApiError && e.problem.errors) {
        for (const [k, v] of Object.entries(e.problem.errors)) formErr[k] = k === 'email' ? 'Enter an email address like name@company.com.' : v;
      } else toasts.error("Couldn't save changes. Try again.");
      return false;
    }
  }
  async function saveProfile(e: SubmitEvent) {
    e.preventDefault();
    formErr = {};
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(form.email.trim())) {
      formErr.email = 'Enter an email address like name@company.com.';
      return;
    }
    saving = true;
    await patch({ display_name: form.display_name.trim(), email: form.email.trim(), department: form.department.trim(), country: form.country, is_admin: form.is_admin }, 'Changes saved.');
    saving = false;
  }
  async function setFactor(f: S['Factor'], on: boolean) {
    if (!user) return;
    const prev = [...user.factors];
    const next = on ? [...new Set([...prev, f])] : prev.filter((x) => x !== f);
    await patch({ factors: next }, on ? `${f} enrolled.` : `${f} removed.`, { factors: prev });
  }
  async function suspend() {
    if (!user) return;
    suspendOpen = false;
    const name = user.display_name;
    await patch({ status: 'suspended' }, `${name} suspended.`, { status: 'active' });
  }
  async function addToGroup() {
    if (!addGroup || !user) return;
    const g = addGroup;
    addGroup = '';
    try {
      await unwrap(api.POST('/api/v1/groups/{groupId}/members', { params: { path: { groupId: g } }, body: { user_ids: [id] } }));
      toasts.success(`Added to ${refs.groupName(g)}.`);
      await load();
      access = null;
      onchanged();
    } catch {
      toasts.error("Couldn't add to the group. Try again.");
    }
  }
  async function removeFromGroup(g: S['NamedRef']) {
    try {
      await unwrap(api.DELETE('/api/v1/groups/{groupId}/members/{userId}', { params: { path: { groupId: g.id, userId: id } } }));
      toasts.success(`Removed from ${g.name}.`, {
        label: 'Undo',
        run: async () => {
          await api.POST('/api/v1/groups/{groupId}/members', { params: { path: { groupId: g.id } }, body: { user_ids: [id] } });
          void load();
        },
      });
      await load();
      access = null;
      onchanged();
    } catch {
      toasts.error(`Couldn't remove from ${g.name}. Try again.`);
    }
  }
  async function why(item: S['UserAccess']['items'][number]) {
    if (whyFor === item.app.id) {
      whyFor = null;
      return;
    }
    whyFor = item.app.id;
    whyResult = null;
    whyErr = false;
    const ctx = access?.context ?? {};
    try {
      whyResult = await unwrap(
        api.POST('/api/v1/policies/{policyId}/simulate', {
          params: { path: { policyId: item.policy.id } },
          body: {
            against: 'published',
            context: {
              user_id: id,
              app_id: item.app.id,
              zone_id: ctx.zone_id ?? refs.defaultZone?.id ?? '',
              country: ctx.country ?? user?.country ?? 'US',
              platform: ctx.platform ?? 'windows',
              risk: ctx.risk ?? 'low',
            },
          },
        }),
      );
    } catch {
      whyErr = true;
    }
  }
  const otherGroups = $derived(user ? refs.groups.filter((g) => !user!.groups.some((x) => x.id === g.id)) : []);
</script>

<Drawer title={user?.display_name ?? 'Person'} subtitle={user?.email} {onclose}>
  {#snippet header()}{#if user}<Avatar name={user.display_name} size={36} />{/if}{/snippet}
  {#if error}
    <div class="p-5"><ErrorPanel message={error} onretry={load} /></div>
  {:else if !user}
    <div class="space-y-3 p-5" aria-busy="true"><Skeleton class="h-8 w-full" /><Skeleton class="h-8 w-full" /><Skeleton class="h-8 w-2/3" /><p class="sr-only">Loading person</p></div>
  {:else}
    <div class="flex flex-wrap items-center gap-2 px-5 pt-3">
      <Badge tone={user.status === 'active' ? 'success' : 'danger'}>{user.status === 'active' ? 'Active' : 'Suspended'}</Badge>
      {#if user.is_admin}<Badge tone="accent">Admin</Badge>{/if}
      {#if !user.has_password}<Badge tone="warn">No password</Badge>{/if}
    </div>
    <div class="pt-3">
      <Tabs label="Person sections" idPrefix="pd" bind:active={tab} tabs={[{ id: 'profile', label: 'Profile' }, { id: 'groups', label: 'Groups' }, { id: 'factors', label: 'Factors' }, { id: 'apps', label: 'Apps' }, { id: 'activity', label: 'Activity' }]} />
    </div>
    <div role="tabpanel" id="pd-panel-{tab}" aria-labelledby="pd-tab-{tab}" class="p-5">
      {#if tab === 'profile'}
        <form class="space-y-3" onsubmit={saveProfile} novalidate>
          <Input id="pf-name" label="Name" bind:value={form.display_name} error={formErr.display_name} maxlength={120} />
          <Input id="pf-email" label="Email" type="email" bind:value={form.email} error={formErr.email} />
          <div class="grid grid-cols-2 gap-3">
            <Input id="pf-dept" label="Department" bind:value={form.department} error={formErr.department} />
            <Select id="pf-country" label="Country" bind:value={form.country} options={COUNTRIES.some((c) => c.code === form.country) ? COUNTRIES.map((c) => ({ value: c.code, label: c.name })) : [{ value: form.country, label: form.country }, ...COUNTRIES.map((c) => ({ value: c.code, label: c.name }))]} />
          </div>
          <div class="flex items-center justify-between rounded-sm border border-border p-3">
            <div><p class="text-sm font-medium">Admin console access</p><p class="text-xs text-muted">Admins can sign in here and change everything.</p></div>
            <Switch checked={form.is_admin} label="Admin console access" onchange={(v) => (form.is_admin = v)} />
          </div>
          <div class="flex justify-end gap-2 pt-1">
            <Button type="button" onclick={resetForm}>Cancel</Button>
            <Button type="submit" variant="primary" loading={saving}>Save</Button>
          </div>
        </form>
      {:else if tab === 'groups'}
        <div class="mb-4 flex flex-wrap gap-1.5">
          {#each user.groups as g (g.id)}
            <span class="inline-flex h-7 items-center gap-1 rounded-sm border border-border bg-raised pl-2 text-sm">
              <a href="/groups/{g.id}" class="hover:underline">{g.name}</a>
              <button type="button" class="rounded-sm p-1 text-muted hover:text-danger" aria-label="Remove from {g.name}" onclick={() => removeFromGroup(g)}><Icon name="x" size={12} /></button>
            </span>
          {:else}
            <p class="text-sm text-muted">Not in any group, so this person can't reach any app.</p>
          {/each}
        </div>
        <div class="flex items-end gap-2">
          <Select id="pd-add-group" label="Add to group" class="flex-1" bind:value={addGroup} options={[{ value: '', label: 'Choose a group…' }, ...otherGroups.map((g) => ({ value: g.id, label: g.name }))]} />
          <Button variant="primary" disabled={!addGroup} disabledReason="Choose a group first" onclick={addToGroup}>Add</Button>
        </div>
      {:else if tab === 'factors'}
        <p class="mb-3 text-sm text-muted">Enrollment flags used by MFA rules. Real enrollment ceremonies are out of scope for this demo.</p>
        <ul class="divide-y divide-border rounded-md border border-border">
          {#each [{ f: 'webauthn', l: 'WebAuthn (security key or passkey)' }, { f: 'totp', l: 'TOTP (authenticator app)' }] as const as x (x.f)}
            {@const on = user.factors.includes(x.f)}
            <li class="flex items-center gap-3 p-3">
              <div class="flex-1"><p class="font-mono text-sm">{x.f}</p><p class="text-xs text-muted">{x.l}</p></div>
              <Badge tone={on ? 'success' : 'neutral'}>{on ? 'Enrolled' : 'Not enrolled'}</Badge>
              <Button size="sm" onclick={() => setFactor(x.f, !on)}>{on ? 'Remove' : 'Enroll'}</Button>
            </li>
          {/each}
        </ul>
        {#if !user.factors.length}<p class="mt-3 flex items-center gap-1 text-xs text-warn"><Icon name="alert" size={12} />No factor enrolled: any MFA rule will deny this person.</p>{/if}
      {:else if tab === 'apps'}
        <h3 class="mb-2 text-sm font-semibold">Apps this person can reach</h3>
        {#if accessErr}
          <ErrorPanel message="Couldn't load access. Try again." onretry={loadAccess} />
        {:else if !access}
          <div class="space-y-2" aria-busy="true">{#each Array(4) as _, i (i)}<Skeleton class="h-10 w-full" />{/each}</div>
        {:else if !access.items.length}
          <p class="text-sm text-muted">No apps assigned through this person's groups.</p>
        {:else}
          <p class="mb-2 text-xs text-muted">Under each app's published policy, signing in from the default zone, {access.context.country ?? user.country}, {access.context.platform ?? 'windows'}, {access.context.risk ?? 'low'} risk.</p>
          <ul class="divide-y divide-border rounded-md border border-border">
            {#each access.items as it (it.app.id)}
              <li class="p-3">
                <div class="flex items-center gap-2">
                  <span class="min-w-0 flex-1"><span class="block truncate text-sm font-medium">{it.app.display_name}</span><span class="block truncate text-xs text-muted">via {it.via_groups.join(', ')} · {it.policy.name}</span></span>
                  <OutcomeChip outcome={it.decision.outcome} factor={it.decision.factor} frequency={it.decision.frequency} hours={it.decision.hours} />
                  <Button size="sm" variant="ghost" aria-expanded={whyFor === it.app.id} onclick={() => why(it)}>Why?</Button>
                </div>
                {#if whyFor === it.app.id}
                  <div class="mt-2 rounded-sm bg-sunken p-2">
                    <p class="mb-1 text-xs text-muted">{it.decision.matched_rule_name ? `Matched: ${it.decision.matched_rule_name}` : REASON_TEXT[it.decision.reason]}</p>
                    {#if whyErr}<p class="text-xs text-danger">Couldn't load the trace.</p>{:else if whyResult}<Trace trace={whyResult.trace} decision={whyResult.decision} />{:else}<Skeleton class="h-16 w-full" />{/if}
                  </div>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      {:else}
        {#if eventsErr}
          <ErrorPanel message="Couldn't load activity. Try again." onretry={loadEvents} />
        {:else if !events}
          <div class="space-y-2" aria-busy="true">{#each Array(5) as _, i (i)}<Skeleton class="h-9 w-full" />{/each}</div>
        {:else if !events.length}
          <p class="text-sm text-muted">No sign-ins yet.</p>
        {:else}
          <ul class="divide-y divide-border rounded-md border border-border">
            {#each events as ev (ev.id)}
              <li class="p-3">
                <div class="flex items-center gap-2 text-sm">
                  <span class="w-28 shrink-0 text-xs text-muted">{fmtTime(ev.occurred_at)}</span>
                  <span class="min-w-0 flex-1 truncate">{ev.app.display_name}</span>
                  <OutcomeChip outcome={ev.outcome} detail={false} />
                  <Button size="sm" variant="ghost" aria-expanded={openTrace === ev.id} onclick={() => (openTrace = openTrace === ev.id ? null : ev.id)}>{openTrace === ev.id ? 'Hide trace' : 'Show trace'}</Button>
                </div>
                {#if openTrace === ev.id}<div class="mt-2 rounded-sm bg-sunken p-2"><Trace trace={ev.trace} /></div>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    {#if user}
      {#if user.status === 'active'}
        <Button variant="danger" onclick={() => (suspendOpen = true)}>Suspend</Button>
      {:else}
        <Button variant="primary" onclick={() => patch({ status: 'active' }, `${user!.display_name} activated.`, { status: 'suspended' })}>Activate</Button>
      {/if}
    {/if}
  {/snippet}
</Drawer>

{#if suspendOpen && user}
  {@const first = user.display_name.split(' ')[0]}
  <Modal title="Suspend {user.display_name}?" alert initial="[data-safe]" onclose={() => (suspendOpen = false)}>
    <p>{first} will be signed out and denied everywhere until you activate their account.</p>
    {#snippet footer()}
      <Button data-safe onclick={() => (suspendOpen = false)}>Cancel</Button>
      <Button variant="danger-solid" onclick={suspend}>Suspend</Button>
    {/snippet}
  </Modal>
{/if}
