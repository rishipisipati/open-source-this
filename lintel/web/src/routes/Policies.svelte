<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, type S } from '../lib/api/client';
  import PageHeader from '../lib/ui/PageHeader.svelte';
  import Table from '../lib/ui/Table.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Badge from '../lib/ui/Badge.svelte';
  import Modal from '../lib/ui/Modal.svelte';
  import Input from '../lib/ui/Input.svelte';
  import Select from '../lib/ui/Select.svelte';
  import EmptyState from '../lib/ui/EmptyState.svelte';
  import ErrorPanel from '../lib/ui/ErrorPanel.svelte';
  import { router } from '../lib/router.svelte';
  import { refs } from '../lib/stores/refs.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { layers } from '../lib/stores/layers.svelte';
  import { relTime, isTyping } from '../lib/util';

  let items = $state<S['PolicySummary'][]>([]);
  let loading = $state(true);
  let error = $state(false);
  let creating = $state(false);
  let name = $state('');
  let def = $state('deny');
  let nameErr = $state<string | null>(null);
  let busy = $state(false);

  async function load() {
    loading = true;
    error = false;
    try {
      await refs.loadPolicies(true);
      items = refs.policies;
    } catch {
      error = true;
    } finally {
      loading = false;
    }
  }
  onMount(load);

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim()) {
      nameErr = 'Give the policy a name.';
      return;
    }
    busy = true;
    try {
      const p = await unwrap(api.POST('/api/v1/policies', { body: { name: name.trim(), default_action: { type: def as 'deny' } } }));
      toasts.success('Policy created.');
      refs.loadPolicies(true).catch(() => {});
      creating = false;
      router.go(`/policies/${p.id}`);
    } catch (err) {
      nameErr = err instanceof ApiError && err.status === 409 ? 'A policy with that name already exists.' : err instanceof ApiError && err.problem.errors?.name ? err.problem.errors.name : null;
      if (!nameErr) toasts.error("Couldn't create the policy. Try again.");
    } finally {
      busy = false;
    }
  }
  function openNew() {
    name = '';
    def = 'deny';
    nameErr = null;
    creating = true;
  }
  function onkey(e: KeyboardEvent) {
    if (e.key === 'n' && !isTyping(e) && !layers.any && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      openNew();
    }
  }
</script>

<svelte:window onkeydown={onkey} />
<PageHeader title="Policies" subtitle="Ordered rules that decide who is allowed, challenged with MFA or denied.">
  {#snippet actions()}<Button variant="primary" onclick={openNew}>New policy</Button>{/snippet}
</PageHeader>

<div class="p-6">
  {#if error}
    <ErrorPanel message="Couldn't load policies. Try again." onretry={load} />
  {:else if !loading && !items.length}
    <div class="card"><EmptyState message="No policies yet. A policy decides who is allowed, challenged with MFA or denied."><Button variant="primary" onclick={openNew}>New policy</Button></EmptyState></div>
  {:else}
    <div class="card overflow-hidden">
      <Table
        label="Policies"
        keyboard
        {loading}
        loadingLabel="Loading policies"
        skeletonRows={4}
        rows={items}
        rowKey={(r) => r.id}
        onopen={(r) => router.go(`/policies/${r.id}`)}
        columns={[
          { key: 'name', label: 'Policy', class: 'w-[34%]' },
          { key: 'apps', label: 'Applies to', align: 'right' },
          { key: 'version', label: 'Published', align: 'right' },
          { key: 'draft', label: 'Draft' },
          { key: 'updated', label: 'Updated' },
        ]}
      >
        {#snippet cell(r, k)}
          {#if k === 'name'}<a href="/policies/{r.id}" class="font-semibold hover:underline">{r.name}</a>
          {:else if k === 'apps'}{r.app_count} {r.app_count === 1 ? 'app' : 'apps'}
          {:else if k === 'version'}<span class="font-mono text-xs">v{r.published_version}</span>
          {:else if k === 'draft'}{#if r.draft_change_count}<Badge tone="warn">{r.draft_change_count} {r.draft_change_count === 1 ? 'change' : 'changes'}</Badge>{:else}<Badge>No changes</Badge>{/if}
          {:else}<span class="text-muted">{relTime(r.updated_at)}</span>{/if}
        {/snippet}
      </Table>
    </div>
  {/if}
</div>

{#if creating}
  <Modal title="New policy" onclose={() => (creating = false)}>
    <form id="new-policy" class="space-y-3" onsubmit={create}>
      <Input id="np-name" label="Name" bind:value={name} error={nameErr} maxlength={80} required />
      <Select id="np-default" label="Default rule" help="Applies when no rule matches. You can change it in the studio." bind:value={def} options={[{ value: 'deny', label: 'Deny' }, { value: 'allow', label: 'Allow' }]} />
    </form>
    {#snippet footer()}
      <Button onclick={() => (creating = false)}>Cancel</Button>
      <Button variant="primary" type="submit" form="new-policy" loading={busy}>Create policy</Button>
    {/snippet}
  </Modal>
{/if}
