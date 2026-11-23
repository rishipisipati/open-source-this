<script lang="ts">
  import { api, unwrap, ApiError } from '../../api/client';
  import type { AccessEntry, ItemDetail, ReachPreview, Trace } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { session } from '../../session.svelte';
  import { toasts } from '../../toast.svelte';
  import { principalKind } from '../../format';
  import { itemName } from '../../grants';
  import PrincipalGlyph from '../../components/ui/PrincipalGlyph.svelte';
  import RoleBadge from '../../components/ui/RoleBadge.svelte';
  import TraceList from '../../components/ui/TraceList.svelte';
  import Button from '../../components/ui/Button.svelte';
  import Modal from '../../components/ui/Modal.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import EmptyState from '../../components/ui/EmptyState.svelte';
  import ImpactSummary from '../../components/domain/ImpactSummary.svelte';

  let { item, onchanged }: { item: ItemDetail; onchanged: () => void } = $props();

  const res = new Resource<AccessEntry[]>();
  const load = () => res.load(async (signal) => (await unwrap(api.GET('/items/{item_id}/access', { params: { path: { item_id: item.id } }, signal }))).entries);
  $effect(() => {
    void load();
  });

  let open = $state<string | null>(null);
  const traces: Record<string, { status: 'loading' | 'ready' | 'error'; trace?: Trace; error?: ApiError }> = $state({});

  async function toggleTrace(e: AccessEntry) {
    const id = e.principal.id;
    open = open === id ? null : id;
    if (open && !traces[id]) {
      traces[id] = { status: 'loading' };
      try {
        const t = await unwrap(api.GET('/reach/trace', { params: { query: { principal_id: id, item_id: item.id } } }));
        traces[id] = { status: 'ready', trace: t };
      } catch (err) {
        traces[id] = { status: 'error', error: err instanceof ApiError ? err : undefined };
      }
    }
  }

  // Remove flow: preview grant_remove, then DELETE /grants/{id}.
  let removing = $state<AccessEntry | null>(null);
  let rmPreview = $state<ReachPreview | null>(null);
  let rmError = $state<ApiError | null>(null);
  let rmBusy = $state(false);
  async function startRemove(e: AccessEntry) {
    if (!e.grant_id) return;
    removing = e;
    rmPreview = null;
    rmError = null;
    try {
      rmPreview = await unwrap(api.POST('/reach/preview', { body: { changes: [{ op: 'grant_remove', grant_id: e.grant_id }] } }));
    } catch (err) {
      rmError = err instanceof ApiError ? err : null;
    }
  }
  async function confirmRemove() {
    const e = removing;
    if (!e?.grant_id) return;
    rmBusy = true;
    try {
      await unwrap(api.DELETE('/grants/{grant_id}', { params: { path: { grant_id: e.grant_id } } }));
      toasts.show(`Removed ${e.principal.name} from ${itemName(item.path)}`);
      removing = null;
      void load();
      onchanged();
    } catch (err) {
      rmError = err instanceof ApiError ? err : null;
    } finally {
      rmBusy = false;
    }
  }

  const canShare = $derived(item.can.includes('share'));
  const removeReason = $derived(session.writeBlock ?? (canShare ? null : (item.read_only_reason ?? 'You need Manager on this item to remove access')));
</script>

<div class="p-2">
  {#if res.status === 'loading' || res.status === 'idle'}
    <div aria-hidden="true" class="flex flex-col gap-3 p-2">
      {#each [1, 2, 3, 4] as i (i)}<div class="flex items-center gap-3"><span class="skeleton size-5 rounded-pill"></span><span class="skeleton h-3 w-40 rounded-sm"></span></div>{/each}
    </div>
  {:else if res.status === 'error'}
    <ErrorState title="Couldn't load access" error={res.error} onretry={load} />
  {:else if res.data && res.data.length === 0}
    <EmptyState icon="user" title="Only admins reach this" body="No grants apply here yet. Share it to give someone access." />
  {:else if res.data}
    <ul class="flex flex-col">
      {#each res.data as e (e.principal.id)}
        {@const pid = e.principal.id}
        <li class="relative rounded-md px-2 py-2 hover:bg-sunken/60 {e.blocked ? 'pl-3' : ''}">
          {#if e.blocked}<span class="hatch-blocked absolute inset-y-1 left-0 w-1 rounded-xs" aria-hidden="true"></span>{/if}
          <div class="flex items-center gap-2">
            <PrincipalGlyph kind={principalKind(e.principal)} name={e.principal.name} />
            <span class="min-w-0 flex-1 truncate font-semibold text-ink">{e.principal.name}</span>
            {#if e.role}<RoleBadge role={e.role} />{:else if e.blocked}<span class="rounded-sm border border-blocked px-1.5 text-2xs font-semibold text-blocked">Blocked</span>{/if}
          </div>
          <p class="mt-0.5 pl-7 text-xs {e.blocked ? 'text-blocked' : 'text-muted'}">{e.why}{#if e.blocked}. {e.blocked.detail}.{/if}</p>
          <div class="mt-1 flex gap-1 pl-6">
            <Button size="sm" variant="ghost" icon={open === pid ? 'chevron-down' : 'chevron-right'} aria-expanded={open === pid} onclick={() => toggleTrace(e)}>Trace</Button>
            {#if session.isAdmin && !session.readOnly && pid !== session.user?.id}
              <Button size="sm" variant="ghost" icon="eye" onclick={() => session.viewAs(pid)}>View as</Button>
            {/if}
            {#if e.grant_id}
              <Button size="sm" variant="ghost" icon="x" disabledReason={removeReason} onclick={() => startRemove(e)}>Remove</Button>
            {/if}
          </div>
          {#if open === pid}
            {@const t = traces[pid]}
            <div class="mt-2 ml-7 rounded-md border border-line bg-surface p-3">
              {#if !t || t.status === 'loading'}
                <span class="skeleton block h-3 w-48 rounded-sm" aria-hidden="true"></span>
              {:else if t.status === 'error'}
                <p role="alert" class="text-sm text-danger">{t.error?.detail ?? "Couldn't load the trace."}</p>
              {:else if t.trace}
                <TraceList steps={t.trace.steps} />
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

{#if removing}
  {@const r = removing}
  <Modal title="Remove {r.principal.name}?" onclose={() => (removing = null)}>
    <p class="mb-3 text-sm text-muted">Removes the direct grant on <span class="font-mono">{item.path}</span>. Access through groups or parent folders stays.</p>
    <ImpactSummary preview={rmPreview} loading={!rmPreview && !rmError} error={rmError} lossVerb="would become unreachable" />
    {#snippet footer()}
      <Button data-cancel onclick={() => (removing = null)}>Cancel</Button>
      <Button variant="danger" icon="x" loading={rmBusy} disabled={!rmPreview} onclick={confirmRemove}>Remove access</Button>
    {/snippet}
  </Modal>
{/if}

