<script lang="ts">
  import Plus from '@lucide/svelte/icons/plus';
  import Building from '@lucide/svelte/icons/building-2';
  import Button from '../lib/components/Button.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import TextInput from '../lib/components/TextInput.svelte';
  import NumberInput from '../lib/components/NumberInput.svelte';
  import Select from '../lib/components/Select.svelte';
  import Checkbox from '../lib/components/Checkbox.svelte';
  import { api, unwrap, ApiError, type Schemas } from '../lib/api/client';
  import { resource, invalidate } from '../lib/stores/resource.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { toasts } from '../lib/stores/ui.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { shortcuts } from '../lib/stores/shortcuts.svelte';
  import { fmtDate, fmtShares, initials, todayISO } from '../lib/format';

  page.set({ crumbs: [{ label: 'Companies' }], title: 'Companies' });
  $effect(() => shortcuts.register({ n: () => router.navigate('/companies/new') }));

  const list = resource(
    () => 'companies',
    async () => {
      const p = await unwrap(api.GET('/companies'));
      session.companies = p.items;
      return p.items;
    },
  );

  // Roving focus over cards.
  let gridEl: HTMLUListElement | undefined = $state();
  function onkey(e: KeyboardEvent) {
    const links = [...(gridEl?.querySelectorAll<HTMLAnchorElement>('a[data-card]') ?? [])];
    const i = links.indexOf(document.activeElement as HTMLAnchorElement);
    if (i < 0) return;
    const delta = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
    if (!delta) return;
    e.preventDefault();
    links[(i + delta + links.length) % links.length]?.focus();
  }

  let demoLoading = $state(false);
  async function loadDemo() {
    demoLoading = true;
    try {
      await unwrap(api.POST('/demo-data'));
      invalidate('companies');
      list.reload();
      toasts.success('Loaded the demo companies.');
    } catch (e) {
      toasts.error(e instanceof ApiError && e.code === 'demo_exists' ? 'The demo companies already exist.' : e instanceof ApiError && e.code === 'forbidden' ? 'Only an admin can load demo data.' : 'Couldn’t load the demo companies. Try again.');
    } finally {
      demoLoading = false;
    }
  }

  // ---------------------------------------------------------------- create (F2)
  const creating = $derived(router.route.name === 'companies-new');
  let name = $state('');
  let currency = $state('USD');
  let incDate = $state('');
  let withCommon = $state(true);
  let commonAuth = $state('10000000');
  let withPool = $state(true);
  let poolReserve = $state('1500000');
  let submitted = $state(false);
  let saving = $state(false);
  let serverName = $state<string | null>(null);
  let formError = $state<string | null>(null);

  const errs = $derived.by(() => {
    const e: Record<string, string> = {};
    const n = name.trim();
    if (!n) e.name = 'Enter a company name.';
    else if (n.length > 120) e.name = 'Keep the name under 120 characters.';
    else if ((session.companies ?? []).some((c) => c.name.toLowerCase() === n.toLowerCase())) e.name = `A company named “${n}” already exists. Use a different name.`;
    if (serverName) e.name = serverName;
    if (incDate && incDate > todayISO()) e.incDate = 'Incorporation date can’t be in the future.';
    if (withCommon && (!commonAuth || BigInt(commonAuth) < 1n)) e.commonAuth = 'Enter the number of authorized common shares, like 10,000,000.';
    if (withCommon && withPool && commonAuth && poolReserve && BigInt(poolReserve) > BigInt(commonAuth)) e.pool = `The pool can’t reserve more than the ${fmtShares(commonAuth)} authorized common shares.`;
    return e;
  });

  async function create(e: SubmitEvent) {
    e.preventDefault();
    submitted = true;
    if (Object.keys(errs).length) {
      document.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
      return;
    }
    saving = true;
    formError = null;
    try {
      const body: Schemas['CompanyCreate'] = {
        name: name.trim(),
        currency,
        incorporationDate: incDate || null,
        commonClass: withCommon ? { authorized: Number(commonAuth) } : null,
        optionPool: withCommon && withPool ? { name: 'Equity incentive plan', reservedShares: Number(poolReserve || '0') } : null,
      };
      const c = await unwrap(api.POST('/companies', { body }));
      session.companies = null;
      session.setCompany(c);
      invalidate('companies');
      await router.navigate(cpath(c.id));
      toasts.success(`Created ${c.name}. Next, add stakeholders or import a ledger.`);
    } catch (err) {
      if (err instanceof ApiError && err.errors.some((x) => x.code === 'name_taken')) serverName = `A company named “${name.trim()}” already exists. Use a different name.`;
      else formError = err instanceof ApiError ? (err.problem?.detail ?? 'Couldn’t create the company.') : 'Couldn’t create the company.';
    } finally {
      saving = false;
    }
  }
  const show = (k: string) => (submitted ? errs[k] : null) ?? null;
</script>

<div class="mx-auto max-w-5xl px-6 py-6">
  <PageHeader title="Companies" overline="Workspace">
    {#snippet sub()}One ledger per company. Pick one to open its cap table.{/snippet}
    {#snippet actions()}<Button variant="primary" icon={Plus} href="/companies/new" kbd="N">New company</Button>{/snippet}
  </PageHeader>

  <div class="mt-6">
    {#if list.loading}
      <ul class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3" aria-busy="true">
        {#each [0, 1, 2] as i (i)}<li class="panel h-[132px] p-4"><Skeleton w="50%" h="16px" /><Skeleton w="30%" h="12px" class="mt-2" /><Skeleton w="70%" h="22px" class="mt-6" /></li>{/each}
      </ul>
    {:else if list.error}
      <ErrorCard what="companies" error={list.error} onretry={list.reload} />
    {:else if list.data && list.data.length === 0}
      <div class="panel">
        <EmptyState icon={Building} title="Add your first company" body="Tranche keeps one ledger per company. You can also load the demo data to explore.">
          {#snippet actions()}
            <Button variant="primary" icon={Plus} href="/companies/new">New company</Button>
            {#if session.user?.role === 'admin'}<Button loading={demoLoading} loadingLabel="Loading…" onclick={loadDemo}>Load demo companies</Button>{/if}
          {/snippet}
        </EmptyState>
      </div>
    {:else if list.data}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <ul bind:this={gridEl} class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3" onkeydown={onkey}>
        {#each list.data as c (c.id)}
          <li>
            <a data-card href={cpath(c.id)} class="panel group block p-4 no-underline transition-colors hover:border-border-strong" onclick={() => session.setCompany(c)}>
              <div class="flex items-center gap-2.5">
                <span class="grid size-8 place-items-center rounded-sm bg-text text-xs font-semibold text-bg">{initials(c.name)}</span>
                <span class="min-w-0">
                  <span class="block truncate font-semibold">{c.name}</span>
                  <span class="block text-xs text-text-muted">{c.currency}{c.incorporationDate ? ` · inc. ${fmtDate(c.incorporationDate)}` : ''}</span>
                </span>
              </div>
              <dl class="mt-4 grid grid-cols-3 gap-2 text-xs">
                <div><dt class="caps-label">FD shares</dt><dd class="num mt-0.5 text-sm">{fmtShares(c.fdShares)}</dd></div>
                <div><dt class="caps-label">Holders</dt><dd class="num mt-0.5 text-sm">{c.stakeholderCount}</dd></div>
                <div><dt class="caps-label">Last tx</dt><dd class="num mt-0.5 text-sm">{fmtDate(c.lastTxDate)}</dd></div>
              </dl>
            </a>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

{#if creating}
  <Modal title="New company" onclose={() => router.navigate('/companies')} width="md" initialFocus="#co-name">
    <form id="create-company" class="mt-1 grid gap-4 text-text" novalidate onsubmit={create}>
      {#if formError}<p class="banner banner-danger" role="alert">{formError}</p>{/if}
      <TextInput id="co-name" label="Company name" required bind:value={name} error={show('name')} oninput={() => (serverName = null)} />
      <div class="grid grid-cols-2 gap-3">
        <Select id="co-cur" label="Currency" bind:value={currency} options={['USD', 'EUR', 'GBP', 'CAD', 'AUD', 'CHF', 'SGD', 'JPY'].map((c) => ({ value: c, label: c }))} />
        <TextInput id="co-inc" label="Incorporation date" type="date" bind:value={incDate} error={show('incDate')} max={todayISO()} />
      </div>
      <Checkbox id="co-common" label="Create a Common class" bind:checked={withCommon} />
      {#if withCommon}
        <NumberInput id="co-auth" label="Common authorized shares" kind="shares" suffix="shares" bind:value={commonAuth} error={show('commonAuth')} />
        <Checkbox id="co-pool" label="Create an option pool (“Equity incentive plan”)" bind:checked={withPool} hint="Reserves shares for grants with a dated pool authorization." />
        {#if withPool}<NumberInput id="co-pool-n" label="Pool reserved shares" kind="shares" suffix="shares" bind:value={poolReserve} error={show('pool')} />{/if}
      {/if}
    </form>
    {#snippet actions()}
      <Button onclick={() => router.navigate('/companies')}>Cancel</Button>
      <Button variant="primary" type="submit" form="create-company" loading={saving} loadingLabel="Creating…">Create company</Button>
    {/snippet}
  </Modal>
{/if}
