<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError, type S } from '../lib/api/client';
  import PageHeader from '../lib/ui/PageHeader.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Modal from '../lib/ui/Modal.svelte';
  import Drawer from '../lib/ui/Drawer.svelte';
  import Badge from '../lib/ui/Badge.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import Skeleton from '../lib/ui/Skeleton.svelte';
  import EmptyState from '../lib/ui/EmptyState.svelte';
  import ErrorPanel from '../lib/ui/ErrorPanel.svelte';
  import AppForm, { type AppFormValue, validRedirect, parseUris } from './AppForm.svelte';
  import { refs } from '../lib/stores/refs.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { layers } from '../lib/stores/layers.svelte';
  import { ui } from '../lib/stores/palette.svelte';
  import { router } from '../lib/router.svelte';
  import { copyText, isTyping } from '../lib/util';

  let loading = $state(true);
  let error = $state(false);
  let creating = $state(false);
  let form = $state<AppFormValue>({ display_name: '', redirect_uris: '', policy_id: '', groups: [] });
  let errors = $state<Record<string, string | null>>({});
  let busy = $state(false);
  let secret = $state<S['AppCreated'] | null>(null);
  let saved = $state(false);
  let grid: HTMLElement | undefined = $state();

  const apps = $derived(refs.apps);
  const editId = $derived(router.query.get('app'));
  const editing = $derived(editId ? apps.find((a) => a.id === editId) ?? null : null);

  async function load() {
    loading = true;
    error = false;
    try {
      await Promise.all([refs.loadApps(true), refs.loadPolicies(), refs.loadGroups()]);
    } catch {
      error = true;
    } finally {
      loading = false;
    }
  }
  onMount(async () => {
    await load();
    if (ui.take('new-app')) openNew();
  });

  function openNew() {
    form = { display_name: '', redirect_uris: '', policy_id: refs.policies[0]?.id ?? '', groups: [] };
    errors = {};
    creating = true;
  }
  function openEdit(a: S['App']) {
    form = { display_name: a.display_name, redirect_uris: a.redirect_uris.join('\n'), policy_id: a.policy.id, groups: a.group_ids.map((id) => ({ id, label: refs.groupName(id) })) };
    errors = {};
    router.setQuery({ app: a.id });
  }
  $effect(() => {
    // Deep link (?app=id) from palette: prime the form once the app is known.
    if (editing && form.display_name === '' && !creating) {
      const a = editing;
      form = { display_name: a.display_name, redirect_uris: a.redirect_uris.join('\n'), policy_id: a.policy.id, groups: a.group_ids.map((id) => ({ id, label: refs.groupName(id) })) };
    }
  });

  function validate(): boolean {
    errors = {};
    if (!form.display_name.trim()) errors.display_name = 'Give the app a name.';
    const uris = parseUris(form.redirect_uris);
    if (!uris.length || uris.some((u) => !validRedirect(u))) errors.redirect_uris = 'Redirect URIs must start with https:// (or http://localhost).';
    if (!form.policy_id) errors.policy_id = 'Pick the policy that guards this app.';
    return !Object.values(errors).some(Boolean);
  }
  function serverErrors(e: unknown) {
    if (e instanceof ApiError && e.problem.errors) {
      for (const [k, v] of Object.entries(e.problem.errors)) errors[k.startsWith('redirect_uris') ? 'redirect_uris' : k] = k.startsWith('redirect_uris') ? 'Redirect URIs must start with https:// (or http://localhost).' : v;
      return true;
    }
    if (e instanceof ApiError && e.status === 409) {
      errors.display_name = 'An app with that name already exists.';
      return true;
    }
    return false;
  }
  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!validate()) return;
    busy = true;
    try {
      const r = await unwrap(
        api.POST('/api/v1/apps', { body: { display_name: form.display_name.trim(), redirect_uris: parseUris(form.redirect_uris), policy_id: form.policy_id, group_ids: form.groups.map((g) => g.id) } as unknown as S['AppCreate'] }),
      );
      creating = false;
      saved = false;
      secret = r;
      refs.loadApps(true).catch(() => {});
      toasts.success('App created.');
    } catch (err) {
      if (!serverErrors(err)) toasts.error("Couldn't create the app. Try again.");
    } finally {
      busy = false;
    }
  }
  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!editing || !validate()) return;
    busy = true;
    try {
      await unwrap(
        api.PATCH('/api/v1/apps/{appId}', {
          params: { path: { appId: editing.id } },
          body: { display_name: form.display_name.trim(), redirect_uris: parseUris(form.redirect_uris), policy_id: form.policy_id, group_ids: form.groups.map((g) => g.id) } as unknown as S['AppPatch'],
        }),
      );
      toasts.success('Changes saved.');
      await refs.loadApps(true);
      closeEdit();
    } catch (err) {
      if (!serverErrors(err)) toasts.error("Couldn't save the app. Try again.");
    } finally {
      busy = false;
    }
  }
  function closeEdit() {
    form.display_name = '';
    router.setQuery({ app: null });
  }
  async function copy(t: string, what: string) {
    if (await copyText(t)) toasts.success(`${what} copied.`);
    else toasts.error(`Couldn't copy. Select the ${what.toLowerCase()} and copy it manually.`);
  }

  function onkey(e: KeyboardEvent) {
    if (isTyping(e) || layers.any || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'n') {
      e.preventDefault();
      openNew();
    }
  }
  async function cardKey(e: KeyboardEvent, i: number) {
    const cols = grid ? getComputedStyle(grid).gridTemplateColumns.split(' ').length : 3;
    const d: Record<string, number> = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: cols, ArrowUp: -cols };
    if (d[e.key] === undefined) return;
    e.preventDefault();
    const n = Math.max(0, Math.min(apps.length - 1, i + d[e.key]!));
    await tick();
    grid?.querySelectorAll<HTMLElement>('[data-card]')[n]?.focus();
  }
</script>

<svelte:window onkeydown={onkey} />
<PageHeader title="Apps" subtitle="OIDC apps that sign people in through Lintel, and the policy that guards each.">
  {#snippet actions()}<Button variant="primary" onclick={openNew}>New app</Button>{/snippet}
</PageHeader>

<div class="p-6">
  {#if error}
    <ErrorPanel message="Couldn't load apps. Try again." onretry={load} />
  {:else if loading && !apps.length}
    <div class="grid gap-4 md:grid-cols-2 xl:grid-cols-3" aria-busy="true">
      {#each Array(6) as _, i (i)}<div class="card p-4"><Skeleton class="h-5 w-1/2" /><Skeleton class="mt-3 h-4 w-3/4" /><Skeleton class="mt-3 h-4 w-1/3" /></div>{/each}
      <p class="sr-only" role="status">Loading apps</p>
    </div>
  {:else if !apps.length}
    <div class="card"><EmptyState message="No apps registered. Register an app so people can sign in through Lintel."><Button variant="primary" onclick={openNew}>New app</Button></EmptyState></div>
  {:else}
    <ul class="grid gap-4 md:grid-cols-2 xl:grid-cols-3" bind:this={grid} aria-label="Registered apps">
      {#each apps as a, i (a.id)}
        <li class="card relative flex flex-col gap-2 p-4 hover:border-border-strong">
          <div class="flex items-start gap-2">
            <span class="flex size-8 items-center justify-center rounded-md bg-sunken text-muted"><Icon name="apps" /></span>
            <button type="button" data-card class="min-w-0 flex-1 truncate text-left text-base font-semibold after:absolute after:inset-0 after:content-['']" onclick={() => openEdit(a)} onkeydown={(e) => cardKey(e, i)}>{a.display_name}</button>
          </div>
          <div class="relative z-10 flex items-center gap-1">
            <code class="truncate font-mono text-xs text-muted">{a.client_id}</code>
            <button type="button" class="rounded-sm p-1 text-muted hover:bg-sunken hover:text-fg" aria-label="Copy client ID for {a.display_name}" title="Copy client ID" onclick={() => copy(a.client_id, 'Client ID')}><Icon name="copy" size={12} /></button>
          </div>
          <div class="flex flex-wrap items-center gap-2 text-xs text-muted">
            <Badge tone="accent">{a.policy.name}</Badge>
            <span>{a.group_ids.length} {a.group_ids.length === 1 ? 'group' : 'groups'} assigned</span>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

{#if creating}
  <Modal title="New app" onclose={() => (creating = false)}>
    <AppForm formId="new-app" bind:value={form} {errors} onsubmit={create} />
    {#snippet footer()}
      <Button onclick={() => (creating = false)}>Cancel</Button>
      <Button variant="primary" type="submit" form="new-app" loading={busy}>Create app</Button>
    {/snippet}
  </Modal>
{/if}

{#if secret}
  {@const s = secret}
  <Modal title="Save your client secret" onclose={() => saved && (secret = null)} alert>
    <p class="mb-3 flex items-start gap-2 rounded-sm border border-warn/40 bg-warn-bg p-2 text-sm text-warn"><Icon name="alert" class="mt-0.5" />This is the only time Lintel shows this secret. Store it now.</p>
    <dl class="space-y-3">
      <div><dt class="label">Client ID</dt><dd class="font-mono text-sm">{s.client_id}</dd></div>
      <div>
        <dt class="label">Client secret</dt>
        <dd class="flex items-center gap-2">
          <code class="min-w-0 flex-1 break-all rounded-sm border border-border bg-sunken p-2 font-mono text-sm" data-testid="client-secret">{s.client_secret}</code>
          <Button size="sm" onclick={() => copy(s.client_secret, 'Secret')}><Icon name="copy" size={12} />Copy</Button>
        </dd>
      </div>
    </dl>
    <label class="mt-4 flex items-center gap-2 text-sm"><input type="checkbox" class="accent-accent" bind:checked={saved} />I saved the secret</label>
    {#snippet footer()}
      <Button variant="primary" disabled={!saved} disabledReason="Confirm you saved the secret first" onclick={() => (secret = null)}>Done</Button>
    {/snippet}
  </Modal>
{/if}

{#if editing}
  {@const a = editing}
  <Drawer title={a.display_name} subtitle="Edit app" onclose={closeEdit}>
    <div class="space-y-4 p-5">
      <div>
        <p class="label">Client ID</p>
        <div class="flex items-center gap-2">
          <code class="flex-1 truncate rounded-sm border border-border bg-sunken px-3 py-1.5 font-mono text-sm">{a.client_id}</code>
          <Button size="sm" onclick={() => copy(a.client_id, 'Client ID')} aria-label="Copy client ID"><Icon name="copy" size={12} />Copy</Button>
        </div>
      </div>
      <AppForm formId="edit-app" bind:value={form} {errors} onsubmit={save} />
    </div>
    {#snippet footer()}
      <Button onclick={closeEdit}>Cancel</Button>
      <Button variant="primary" type="submit" form="edit-app" loading={busy}>Save</Button>
    {/snippet}
  </Drawer>
{/if}
