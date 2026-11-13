<script lang="ts">
  import Plus from '@lucide/svelte/icons/plus';
  import Columns2 from '@lucide/svelte/icons/columns-2';
  import Copy from '@lucide/svelte/icons/copy';
  import Trash from '@lucide/svelte/icons/trash-2';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import Button from '../lib/components/Button.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import { resource, invalidate } from '../lib/stores/resource.svelte';
  import { getScenarios, keys } from '../lib/data';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import { problemText } from '../lib/api/copy';
  import { session } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts } from '../lib/stores/ui.svelte';
  import { shortcuts } from '../lib/stores/shortcuts.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { grid } from '../lib/grid';
  import { fmtMoney, fmtPrice, fmtRelative } from '../lib/format';

  const cid = $derived(router.route.params.cid as string);
  $effect(() => page.set({ crumbs: [{ label: session.company?.name ?? '' }, { label: 'Round modeler' }], title: 'Round scenarios' }));
  const list = resource(() => keys.scenarios(cid), () => getScenarios(cid));
  let selected = $state<string[]>([]);
  let creating = $state(false);
  let confirmDelete = $state(false);
  let busy = $state(false);

  function toggle(id: string) {
    selected = selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id];
  }
  async function create() {
    creating = true;
    try {
      const s = await unwrap(api.POST('/companies/{companyId}/scenarios', { params: { path: { companyId: cid } }, body: {} }));
      invalidate(`scenarios:${cid}`);
      await router.navigate(cpath(cid, `/rounds/${s.id}?new=1`));
    } catch (e) {
      toasts.error(e instanceof ApiError ? problemText(e) : 'Couldn’t create a scenario.');
    } finally {
      creating = false;
    }
  }
  async function duplicate() {
    const id = selected[0];
    if (!id) return;
    busy = true;
    try {
      const s = await unwrap(api.POST('/companies/{companyId}/scenarios', { params: { path: { companyId: cid } }, body: { sourceScenarioId: id } }));
      invalidate(`scenarios:${cid}`);
      toasts.success(`Duplicated as ${s.name}.`);
      await router.navigate(cpath(cid, `/rounds/${s.id}`));
    } catch (e) {
      toasts.error(e instanceof ApiError ? problemText(e) : 'Couldn’t duplicate.');
    } finally {
      busy = false;
    }
  }
  async function remove() {
    busy = true;
    try {
      for (const id of selected) await unwrap(api.DELETE('/companies/{companyId}/scenarios/{scenarioId}', { params: { path: { companyId: cid, scenarioId: id } } }));
      toasts.success(selected.length === 1 ? `Deleted ${nameOf(selected[0])}.` : `Deleted ${selected.length} scenarios.`);
      selected = [];
      invalidate(`scenarios:${cid}`);
      list.reload();
    } catch (e) {
      toasts.error(e instanceof ApiError ? problemText(e) : 'Couldn’t delete.');
    } finally {
      busy = false;
      confirmDelete = false;
    }
  }
  const nameOf = (id: string | undefined) => list.data?.find((s) => s.id === id)?.name ?? '';
  $effect(() => shortcuts.register({ n: () => void create() }));
  const compareReason = $derived(selected.length < 2 ? 'Select 2 or 3 scenarios to compare.' : selected.length > 3 ? 'Compare at most 3 scenarios.' : null);
</script>

<div class="mx-auto max-w-[1280px] space-y-3 px-6 py-5">
  <PageHeader title="Round scenarios" overline="Priced round · pro forma">
    {#snippet sub()}Model pre-money, new money, pool top-up and SAFE conversion before you sign. Scenarios never touch the ledger.{/snippet}
    {#snippet actions()}<Button variant="primary" icon={Plus} kbd="N" loading={creating} loadingLabel="Creating…" onclick={create}>New scenario</Button>{/snippet}
  </PageHeader>

  {#if list.error}
    <ErrorCard what="scenarios" error={list.error} onretry={list.reload} overviewHref={cpath(cid)} />
  {:else if list.data && list.data.length === 0}
    <div class="panel">
      <EmptyState icon={SlidersHorizontal} title="No scenarios yet" body="Model a priced round to see price per share and everyone’s dilution before you sign.">
        {#snippet actions()}<Button variant="primary" icon={Plus} onclick={create}>New scenario</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="flex flex-wrap items-center gap-2" role="toolbar" aria-label="Scenario actions">
      <Button icon={Columns2} disabledReason={compareReason} href={compareReason ? undefined : cpath(cid, `/rounds/compare?ids=${selected.join(',')}`)}>Compare selected</Button>
      <Button icon={Copy} disabledReason={selected.length !== 1 ? 'Select one scenario to duplicate.' : null} loading={busy && selected.length === 1} onclick={duplicate}>Duplicate</Button>
      <Button icon={Trash} variant="ghost" disabledReason={selected.length === 0 ? 'Select scenarios to delete.' : null} onclick={() => (confirmDelete = true)}>Delete</Button>
      {#if compareReason && selected.length > 0}<p class="text-xs text-text-muted">{compareReason}</p>{/if}
    </div>
    <section class="panel overflow-auto" aria-busy={list.loading}>
      <table class="tbl" role="grid" aria-label="Scenarios" use:grid={{ onopen: (r) => router.navigate(cpath(cid, `/rounds/${r.dataset.id}`)), ontoggle: (r) => toggle(r.dataset.id as string) }}>
        <thead>
          <tr><th scope="col" class="w-10"><span class="vh">Select</span></th><th scope="col">Name</th><th scope="col" class="r">Pre-money</th><th scope="col" class="r">Raise</th><th scope="col" class="r">Post-money</th><th scope="col" class="r">Price per share</th><th scope="col">Pool</th><th scope="col">Updated</th></tr>
        </thead>
        <tbody>
          {#if list.loading}
            {#each [0, 1, 2] as i (i)}<tr><td></td><td colspan="7"><Skeleton /></td></tr>{/each}
          {:else}
            {#each list.data ?? [] as s (s.id)}
              <tr data-row data-id={s.id} tabindex="-1" class="clickable" aria-selected={selected.includes(s.id)} onclick={(e) => !(e.target as HTMLElement).closest('input') && router.navigate(cpath(cid, `/rounds/${s.id}`))}>
                <td><input type="checkbox" tabindex="-1" class="size-3.5 accent-[var(--color-accent)]" aria-label="Select {s.name}" checked={selected.includes(s.id)} onchange={() => toggle(s.id)} /></td>
                <td><a class="font-semibold no-underline hover:underline" tabindex="-1" href={cpath(cid, `/rounds/${s.id}`)}>{s.name}</a>{#if s.stale}<span class="tag tag-warn ml-2">Ledger changed</span>{/if}</td>
                <td class="r">{fmtMoney(s.preMoney)}</td>
                <td class="r">{fmtMoney(s.raise)}</td>
                <td class="r">{fmtMoney(s.postMoney)}</td>
                <td class="r">{s.pricePerShare ? fmtPrice(s.pricePerShare) : '—'}</td>
                <td class="muted">{s.poolMode === 'pre' ? 'Pre-money (shuffle)' : s.poolMode === 'post' ? 'Post-money' : 'None'}</td>
                <td class="text-xs text-text-muted">{fmtRelative(s.updatedAt)} · {s.updatedBy.displayName}</td>
              </tr>
            {/each}
          {/if}
        </tbody>
      </table>
    </section>
    <p class="text-xs text-text-muted">Tip: press <kbd class="kbd">x</kbd> on a focused row to select it.</p>
  {/if}
</div>

{#if confirmDelete}
  <Modal title={selected.length === 1 ? `Delete scenario ${nameOf(selected[0])}?` : `Delete ${selected.length} scenarios?`} alert onclose={() => (confirmDelete = false)} initialFocus="[data-cancel]">
    <p>This doesn’t touch the ledger.</p>
    {#snippet actions()}
      <Button data-cancel onclick={() => (confirmDelete = false)}>Cancel</Button>
      <Button variant="danger" loading={busy} onclick={remove}>Delete scenario{selected.length === 1 ? '' : 's'}</Button>
    {/snippet}
  </Modal>
{/if}
