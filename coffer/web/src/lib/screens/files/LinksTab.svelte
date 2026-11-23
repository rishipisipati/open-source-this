<script lang="ts">
  import { api, unwrap, ApiError } from '../../api/client';
  import type { ItemDetail, ShareLink } from '../../api/types';
  import { session } from '../../session.svelte';
  import { toasts } from '../../toast.svelte';
  import { shortDate, cap } from '../../format';
  import Button from '../../components/ui/Button.svelte';
  import EmptyState from '../../components/ui/EmptyState.svelte';

  let { item, onchanged }: { item: ItemDetail; onchanged: () => void } = $props();

  let creating = $state(false);
  let access = $state<'org' | 'anyone'>('org');
  let expires = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let created = $state<ShareLink | null>(null);
  let copied = $state(false);

  const reason = $derived(session.writeBlock ?? (item.can.includes('manage_links') ? null : (item.read_only_reason ?? 'You need Manager on this item to manage links')));
  const labelBlocks = $derived(item.links.some((l) => l.status === 'blocked'));

  async function create() {
    busy = true;
    error = null;
    try {
      const body = { access, expires_at: expires ? new Date(`${expires}T23:59:59Z`).toISOString() : null };
      created = await unwrap(api.POST('/items/{item_id}/links', { params: { path: { item_id: item.id } }, body }));
      creating = false;
      toasts.show(`Created ${access === 'anyone' ? 'a public' : 'an organization'} link to ${item.name}`);
      onchanged();
    } catch (e) {
      error = e instanceof ApiError ? e.detail : 'Creating the link failed.';
    } finally {
      busy = false;
    }
  }

  async function revoke(l: ShareLink) {
    try {
      await unwrap(api.DELETE('/links/{link_id}', { params: { path: { link_id: l.id } } }));
      toasts.show(`Revoked link ${l.token_prefix}…`);
      onchanged();
    } catch (e) {
      toasts.error(`Couldn't revoke the link. ${e instanceof ApiError ? e.detail : ''}`);
    }
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      toasts.error('Copy failed. Select the link and copy it manually.');
    }
  }

  const statusTone: Record<ShareLink['status'], string> = {
    active: 'bg-success-soft text-success',
    blocked: 'bg-blocked-bg text-blocked',
    expired: 'bg-sunken text-muted',
    revoked: 'bg-sunken text-muted',
  };
</script>

<div class="flex flex-col gap-3 p-4">
  {#if created?.url}
    <div class="rounded-md border border-accent bg-accent-soft p-3" role="status">
      <p class="text-sm font-semibold text-ink">Link created. Copy it now: Coffer stores only a hash.</p>
      <div class="mt-2 flex items-center gap-2">
        <code class="min-w-0 flex-1 truncate rounded-sm bg-raised px-2 py-1 font-mono text-xs" title={created.url}>{created.url}</code>
        <Button size="sm" icon={copied ? 'check' : 'copy'} onclick={() => copy(created!.url!)}>{copied ? 'Copied' : 'Copy'}</Button>
      </div>
    </div>
  {/if}

  {#if item.links.length === 0 && !creating}
    <EmptyState icon="link" title="No share links" body="A link opens this item for your organization or for anyone with the URL. Label rules still apply." >
      {#snippet action()}<Button variant="primary" icon="plus" disabledReason={reason} onclick={() => (creating = true)}>Create link</Button>{/snippet}
    </EmptyState>
  {:else}
    <ul class="flex flex-col gap-2">
      {#each item.links as l (l.id)}
        <li class="relative overflow-hidden rounded-md border border-line bg-surface py-2 pr-2 {l.status === 'blocked' ? 'pl-4' : 'pl-3'}">
          {#if l.status === 'blocked'}<span class="hatch-blocked absolute inset-y-0 left-0 w-1.5" aria-hidden="true"></span>{/if}
          <div class="flex items-center gap-2">
            <span class="font-mono text-sm text-ink">{l.token_prefix}…</span>
            <span class="rounded-sm px-1.5 text-2xs font-semibold {statusTone[l.status]}">{cap(l.status)}</span>
            <span class="text-xs text-muted">{l.access === 'anyone' ? 'Anyone with the link' : 'People in your organization'}</span>
            <span class="flex-1"></span>
            {#if l.status !== 'revoked'}
              <Button size="sm" variant="ghost" disabledReason={reason} onclick={() => revoke(l)}>Revoke</Button>
            {/if}
          </div>
          <p class="mt-0.5 text-xs {l.status === 'blocked' ? 'text-blocked' : 'text-muted'}">
            {#if l.status === 'blocked' && l.blocked_by}Blocked by {l.blocked_by.label ? cap(l.blocked_by.label) : 'label'} rule. {l.blocked_by.detail}.{/if}
            Created {shortDate(l.created_at)}{#if l.expires_at} · expires {shortDate(l.expires_at)}{/if}
          </p>
        </li>
      {/each}
    </ul>
    {#if !creating}
      <div><Button icon="plus" disabledReason={reason} onclick={() => (creating = true)}>Create link</Button></div>
    {/if}
  {/if}

  {#if creating}
    <form class="flex flex-col gap-3 rounded-md border border-line bg-surface p-3" onsubmit={(e) => { e.preventDefault(); void create(); }}>
      <fieldset class="flex flex-col gap-1">
        <legend class="mb-1 text-xs font-semibold text-muted">Who can open it</legend>
        <label class="flex items-center gap-2 text-sm"><input type="radio" bind:group={access} value="org" class="accent-(--c-accent)" /> People in your organization (sign-in required)</label>
        <label class="flex items-center gap-2 text-sm"><input type="radio" bind:group={access} value="anyone" class="accent-(--c-accent)" /> Anyone with the link</label>
      </fieldset>
      <div class="flex flex-col gap-1">
        <label for="link-exp-{item.id}" class="text-xs font-semibold text-muted">Expires (optional)</label>
        <input id="link-exp-{item.id}" type="date" bind:value={expires} class="h-control w-44 rounded-md border border-line-strong bg-raised px-2 text-sm" />
      </div>
      {#if labelBlocks}<p class="text-xs text-blocked">This item's label blocks share links; a new link will be refused.</p>{/if}
      {#if error}<p role="alert" class="rounded-md bg-danger-soft px-3 py-2 text-sm text-danger">{error}</p>{/if}
      <div class="flex justify-end gap-2">
        <Button onclick={() => (creating = false)}>Cancel</Button>
        <Button type="submit" variant="primary" loading={busy} disabledReason={reason}>Create link</Button>
      </div>
    </form>
  {/if}
</div>
