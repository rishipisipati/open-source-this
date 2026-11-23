<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity';
  import { api, unwrap, ApiError } from '../../api/client';
  import type { Agent, Principal } from '../../api/types';
  import { session } from '../../session.svelte';
  import { principalKind } from '../../format';
  import Modal from '../../components/ui/Modal.svelte';
  import Button from '../../components/ui/Button.svelte';
  import Input from '../../components/ui/Input.svelte';
  import PrincipalChip from '../../components/ui/PrincipalChip.svelte';
  import PrincipalPicker from '../../components/domain/PrincipalPicker.svelte';
  import ScopePicker from '../../components/domain/ScopePicker.svelte';

  let { onclose, oncreated }: { onclose: () => void; oncreated: (a: Agent) => void } = $props();

  let name = $state('');
  let owner = $state<Principal | null>(session.isAdmin ? null : session.user);
  const scope = new SvelteSet<string>();
  let busy = $state(false);
  let error = $state<string | null>(null);
  let nameError = $state<string | null>(null);
  let token = $state<string | null>(null);
  let created = $state<Agent | null>(null);
  let copied = $state(false);

  async function submit() {
    if (token) return onclose();
    nameError = name.trim() ? null : 'Enter a name.';
    if (nameError) return;
    if (!owner) return void (error = 'Choose an owner.');
    if (scope.size === 0) return void (error = 'Choose at least one scope folder.');
    busy = true;
    error = null;
    try {
      const r = await unwrap(api.POST('/agents', { body: { name: name.trim(), owner_id: owner.id, scope_folder_ids: [...scope] } }));
      token = r.token;
      created = r.agent;
      oncreated(r.agent);
    } catch (e) {
      error = e instanceof ApiError ? e.detail : 'Creating the agent failed.';
    } finally {
      busy = false;
    }
  }

  async function copy() {
    if (!token) return;
    try {
      await navigator.clipboard.writeText(token);
      copied = true;
    } catch {
      error = 'Copy failed. Select the token and copy it manually.';
    }
  }
</script>

<Modal title={token ? `${created?.name ?? 'Agent'} created` : 'Create agent'} {onclose} onsubmit={submit} wide>
  {#if token}
    <div class="flex flex-col gap-3">
      <p class="text-sm text-ink">Copy this token now. Coffer stores only a hash.</p>
      <div class="flex items-center gap-2 rounded-md border border-accent bg-accent-soft p-2">
        <code class="min-w-0 flex-1 font-mono text-sm break-all text-ink" data-testid="agent-token">{token}</code>
        <Button icon={copied ? 'check' : 'copy'} onclick={copy} data-autofocus>{copied ? 'Copied' : 'Copy'}</Button>
      </div>
      <p class="text-xs text-muted">Use it as a bearer token on the token API. If it is lost, create a new agent.</p>
    </div>
  {:else}
    <div class="flex flex-col gap-4">
      <Input label="Name" bind:value={name} error={nameError} data-autofocus maxlength={80} placeholder="Board prep" />
      {#if session.isAdmin}
        {#if owner}
          <div class="flex flex-col gap-1">
            <span class="text-xs font-semibold text-muted">Owner</span>
            <div class="flex items-center gap-2">
              <PrincipalChip kind={principalKind(owner)} name={owner.name} selected class="cursor-default" />
              <Button size="sm" variant="ghost" onclick={() => (owner = null)}>Change</Button>
            </div>
          </div>
        {:else}
          <PrincipalPicker label="Owner" kinds={['person']} placeholder="Search people" onpick={(p) => (owner = p)} />
        {/if}
      {:else}
        <p class="text-sm text-muted">Owner: <strong class="text-ink">{session.user?.name}</strong></p>
      {/if}
      <ScopePicker selected={scope} label="Scope folders" />
      {#if error}<p role="alert" class="rounded-md bg-danger-soft px-3 py-2 text-sm text-danger">{error}</p>{/if}
    </div>
  {/if}
  {#snippet footer()}
    {#if token}
      <Button type="submit" variant="primary">Done</Button>
    {:else}
      <Button data-cancel onclick={onclose}>Cancel</Button>
      <Button type="submit" variant="primary" loading={busy} disabledReason={session.writeBlock}>Create agent</Button>
    {/if}
  {/snippet}
</Modal>
