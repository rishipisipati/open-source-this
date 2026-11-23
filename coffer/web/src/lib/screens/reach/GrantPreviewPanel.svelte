<script lang="ts">
  import type { ApiError } from '../../api/client';
  import type { Principal, ReachPreview, ReachTile, Role } from '../../api/types';
  import { modKey } from '../../format';
  import RoleSelect from '../../components/ui/RoleSelect.svelte';
  import Button from '../../components/ui/Button.svelte';
  import ImpactSummary from '../../components/domain/ImpactSummary.svelte';

  let {
    grantee,
    tile,
    role = $bindable('viewer'),
    preview,
    loading,
    error,
    commitError,
    committing,
    disabledReason,
    oncancel,
    oncommit,
  }: {
    grantee: Principal;
    tile: ReachTile;
    role?: Role;
    preview: ReachPreview | null;
    loading: boolean;
    error: ApiError | null;
    commitError: string | null;
    committing: boolean;
    disabledReason: string | null;
    oncancel: () => void;
    oncommit: () => void;
  } = $props();

  const isAgent = $derived(grantee.kind === 'agent');
</script>

<div class="flex h-full flex-col">
  <h2 class="text-2xs font-semibold tracking-wider text-muted uppercase">Grant preview</h2>
  <p class="mt-3 text-base leading-8 text-ink">
    <strong class="font-semibold">{grantee.name}</strong> gets
    {#if isAgent}<span class="text-muted">no grant</span>{:else}<RoleSelect bind:value={role} label="Role for {grantee.name}" />{/if}
    on <span class="font-mono font-semibold">{tile.path}</span>
  </p>
  <div class="mt-3 min-h-0 flex-1 overflow-y-auto">
    {#if isAgent}
      <p class="rounded-md bg-info-soft px-3 py-2 text-sm text-info" role="status">
        Agents can't hold grants. An agent reaches what its owner reaches, inside its folder scope. Drag its owner or a group instead.
      </p>
    {:else}
      <ImpactSummary {preview} loading={loading || (!preview && !error)} {error} />
      {#if commitError}<p role="alert" class="mt-3 rounded-md bg-danger-soft px-3 py-2 text-sm text-danger">{commitError}</p>{/if}
      <p class="mt-4 text-sm text-muted">Numbers come from the Reach engine. Nothing changes until you commit.</p>
    {/if}
  </div>
  <div class="mt-3 flex items-center justify-end gap-2 border-t border-line pt-3">
    <Button onclick={oncancel} kbd="Esc">Cancel</Button>
    {#if !isAgent}
      <Button variant="primary" class="flex-1" loading={committing} disabled={!preview || loading} {disabledReason} onclick={oncommit} kbd="{modKey}↵">Commit grant</Button>
    {/if}
  </div>
</div>
