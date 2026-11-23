<script lang="ts">
  import { api, unwrap, ApiError, isAbort } from '../../api/client';
  import type { Principal, ReachPreview, Role } from '../../api/types';
  import { session } from '../../session.svelte';
  import { roleName, principalKind } from '../../format';
  import { Debounced } from '../../debounce';
  import { commitGrant } from '../../grants';
  import Modal from '../../components/ui/Modal.svelte';
  import Button from '../../components/ui/Button.svelte';
  import RoleSelect from '../../components/ui/RoleSelect.svelte';
  import PrincipalChip from '../../components/ui/PrincipalChip.svelte';
  import PrincipalPicker from '../../components/domain/PrincipalPicker.svelte';
  import ImpactSummary from '../../components/domain/ImpactSummary.svelte';

  let { item, onclose, ondone }: { item: { id: string; name: string; path: string }; onclose: () => void; ondone: () => void } = $props();

  let principal = $state<Principal | null>(null);
  let role = $state<Role>('viewer');
  let preview = $state<ReachPreview | null>(null);
  let pError = $state<ApiError | null>(null);
  let busy = $state(false);
  let commitError = $state<string | null>(null);

  const run = new Debounced(async (signal: AbortSignal, pid: string, r: Role) => {
    preview = null;
    pError = null;
    try {
      preview = await unwrap(api.POST('/reach/preview', { body: { changes: [{ op: 'grant_add', principal_id: pid, item_id: item.id, role: r }] }, signal }));
    } catch (e) {
      if (!isAbort(e)) pError = e instanceof ApiError ? e : null;
    }
  });
  $effect(() => {
    if (principal) run.run(principal.id, role);
  });
  $effect(() => () => run.cancel());

  async function grant() {
    if (!principal || !preview) return;
    busy = true;
    commitError = null;
    try {
      await commitGrant({ principalId: principal.id, itemId: item.id, role, policyVersion: preview.policy_version, onUndone: ondone });
      ondone();
      onclose();
    } catch (e) {
      if (e instanceof ApiError && e.code === 'stale_policy') {
        commitError = `${e.detail}`;
        run.run(principal.id, role);
      } else commitError = e instanceof ApiError ? e.detail : 'Granting failed.';
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Share {item.name}" {onclose} wide onsubmit={grant}>
  <p class="mb-3 font-mono text-xs text-muted">{item.path}</p>
  <div class="flex items-end gap-2">
    {#if principal}
      <div class="flex flex-1 flex-col gap-1">
        <span class="text-xs font-semibold text-muted">Share with</span>
        <div class="flex h-control items-center gap-2">
          <PrincipalChip kind={principalKind(principal)} name={principal.name} selected class="cursor-default" />
          <Button size="sm" variant="ghost" onclick={() => { principal = null; preview = null; }}>Change</Button>
        </div>
      </div>
    {:else}
      <PrincipalPicker label="Share with" class="flex-1" onpick={(p) => (principal = p)} />
    {/if}
    <div class="flex flex-col gap-1">
      <span class="text-xs font-semibold text-muted" aria-hidden="true">Role</span>
      <span class="flex h-control items-center"><RoleSelect bind:value={role} label="Role" /></span>
    </div>
  </div>
  <div class="mt-4 rounded-md border border-line bg-surface p-4" role="region" aria-label="Grant preview">
    {#if principal}
      <p class="mb-2 text-sm text-ink"><strong>{principal.name}</strong> gets <strong>{roleName(role)}</strong> on <span class="font-mono">{item.path}</span></p>
      <ImpactSummary {preview} loading={!preview && !pError} error={pError} />
    {:else}
      <p class="text-sm text-muted">Pick a person, guest or group to preview what they would reach. Nothing changes until you grant.</p>
    {/if}
    {#if commitError}<p role="alert" class="mt-3 rounded-md bg-danger-soft px-3 py-2 text-sm text-danger">{commitError}</p>{/if}
  </div>
  {#snippet footer()}
    <Button data-cancel onclick={onclose}>Cancel</Button>
    <Button type="submit" variant="primary" loading={busy} disabled={!preview} disabledReason={session.writeBlock}>Grant {roleName(role)}</Button>
  {/snippet}
</Modal>
