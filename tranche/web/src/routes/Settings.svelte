<script lang="ts">
  /** Company settings (flows F2 "Settings") plus this browser's display preferences. */
  import Trash from '@lucide/svelte/icons/trash-2';
  import Button from '../lib/components/Button.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import TextInput from '../lib/components/TextInput.svelte';
  import Select from '../lib/components/Select.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Switch from '../lib/components/Switch.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import { fieldErrorText, problemText } from '../lib/api/copy';
  import { session } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts, theme, density, type ThemePref } from '../lib/stores/ui.svelte';
  import { router } from '../lib/router.svelte';
  import { todayISO, fmtDate, fmtShares } from '../lib/format';

  const cid = $derived(router.route.params.cid as string);
  const co = $derived(session.company);
  $effect(() => page.set({ crumbs: [{ label: co?.name ?? '' }, { label: 'Settings' }], title: 'Settings' }));

  let name = $state('');
  let currency = $state('USD');
  let incorporationDate = $state('');
  let loadedFor = '';
  $effect(() => {
    if (!co || loadedFor === `${co.id}:${co.dataVersion}`) return;
    loadedFor = `${co.id}:${co.dataVersion}`;
    name = co.name;
    currency = co.currency;
    incorporationDate = co.incorporationDate ?? '';
  });

  let attempted = $state(false);
  let touched = $state<Record<string, boolean>>({});
  let server = $state<Record<string, string>>({});
  const errors = $derived({
    name: server.name ?? (!name.trim() ? 'Enter a company name.' : name.trim().length > 120 ? 'Keep the name under 120 characters.' : null),
    incorporationDate: server.incorporationDate ?? (incorporationDate && incorporationDate > todayISO() ? 'Incorporation date can’t be in the future.' : null),
    currency: server.currency ?? null,
  });
  const show = (k: 'name' | 'incorporationDate' | 'currency') => ((attempted || touched[k]) && errors[k]) || null;
  const errList = $derived((['name', 'incorporationDate', 'currency'] as const).filter((k) => errors[k]));
  const dirty = $derived(!!co && (name.trim() !== co.name || currency !== co.currency || (incorporationDate || null) !== co.incorporationDate));

  let saving = $state(false);
  async function save(e: SubmitEvent) {
    e.preventDefault();
    attempted = true;
    if (errList.length) {
      document.getElementById(`set-${errList[0]}`)?.focus();
      return;
    }
    if (!co || !dirty) {
      toasts.info('Nothing to save.');
      return;
    }
    saving = true;
    try {
      const body: { name?: string; currency?: string; incorporationDate?: string | null } = {};
      if (name.trim() !== co.name) body.name = name.trim();
      if (currency !== co.currency) body.currency = currency;
      if ((incorporationDate || null) !== co.incorporationDate) body.incorporationDate = incorporationDate || null;
      const updated = await unwrap(api.PATCH('/companies/{companyId}', { params: { path: { companyId: cid } }, body }));
      session.setCompany(updated);
      void session.loadCompanies(true);
      server = {};
      attempted = false;
      toasts.success('Saved company settings.');
    } catch (err) {
      if (err instanceof ApiError && err.status === 422 && err.errors.length) {
        const out: Record<string, string> = {};
        for (const fe of err.errors) out[fe.pointer.replace(/^\//, '')] = fieldErrorText(fe);
        server = out;
      } else toasts.error(err instanceof ApiError ? problemText(err, 'the settings') : 'Couldn’t save the settings.');
    } finally {
      saving = false;
    }
  }

  let confirmDelete = $state(false);
  let typed = $state('');
  let typedTouched = $state(false);
  let deleting = $state(false);
  const typedError = $derived(typedTouched && co && typed !== co.name ? `The name doesn’t match. Type ${co.name} exactly.` : null);
  async function remove() {
    if (!co) return;
    typedTouched = true;
    if (typed !== co.name) {
      document.getElementById('del-confirm')?.focus();
      return;
    }
    deleting = true;
    try {
      await unwrap(api.DELETE('/companies/{companyId}', { params: { path: { companyId: cid } } }));
      const n = co.name;
      session.setCompany(null);
      void session.loadCompanies(true);
      await router.navigate('/companies', { force: true });
      toasts.success(`Deleted ${n}.`);
    } catch (err) {
      toasts.error(err instanceof ApiError ? (err.status === 403 ? 'Only an admin can delete a company.' : problemText(err, 'the company')) : 'Couldn’t delete the company.');
    } finally {
      deleting = false;
    }
  }
  const isAdmin = $derived(session.user?.role === 'admin');
</script>

<div class="mx-auto max-w-[880px] space-y-4 px-6 py-5">
  <PageHeader title="Settings" overline={co?.name ?? 'Company'}>
    {#snippet sub()}Company details used across the cap table, exports and models.{/snippet}
  </PageHeader>

  <form class="panel space-y-4 p-5" aria-labelledby="co-h" novalidate onsubmit={save}>
    <h2 id="co-h" class="text-sm font-semibold">Company</h2>
    {#if attempted && errList.length}
      <div class="banner banner-danger" role="alert">
        <p class="font-semibold">Fix {errList.length} {errList.length === 1 ? 'field' : 'fields'} to continue</p>
        <ul class="mt-1 list-disc pl-5 text-sm">{#each errList as k (k)}<li><a href="#set-{k}">{errors[k]}</a></li>{/each}</ul>
      </div>
    {/if}
    <TextInput id="set-name" label="Company name" required bind:value={name} maxlength={120} error={show('name')} onblur={() => (touched = { ...touched, name: true })} oninput={() => (server = { ...server, name: '' })} />
    <div class="grid gap-4 sm:grid-cols-2">
      <Select
        id="set-currency"
        label="Currency"
        bind:value={currency}
        disabled={co?.currencyLocked}
        options={['USD', 'EUR', 'GBP', 'CAD', 'AUD', 'CHF', 'SGD', 'JPY'].map((c) => ({ value: c, label: c }))}
        hint={co?.currencyLocked ? 'Currency is locked because the ledger has priced transactions.' : 'Used for every amount in this company.'}
        error={show('currency')}
      />
      <TextInput id="set-incorporationDate" label="Incorporation date" type="date" max={todayISO()} bind:value={incorporationDate} error={show('incorporationDate')} hint="Optional. Transactions can’t be dated before it." onblur={() => (touched = { ...touched, incorporationDate: true })} />
    </div>
    {#if co}
      <dl class="grid grid-cols-2 gap-x-6 gap-y-1 border-t border-border pt-3 text-xs text-text-muted sm:grid-cols-4">
        <div><dt>Fully diluted</dt><dd class="num text-text">{fmtShares(co.fdShares)}</dd></div>
        <div><dt>Stakeholders</dt><dd class="num text-text">{co.stakeholderCount}</dd></div>
        <div><dt>Last transaction</dt><dd class="num text-text">{fmtDate(co.lastTxDate)}</dd></div>
        <div><dt>Ledger version</dt><dd class="num text-text">{co.ledgerVersion}</dd></div>
      </dl>
    {/if}
    <div class="flex justify-end gap-2">
      <Button type="submit" variant="primary" loading={saving} loadingLabel="Saving…">Save changes</Button>
    </div>
  </form>

  <section class="panel space-y-4 p-5" aria-labelledby="pref-h">
    <div>
      <h2 id="pref-h" class="text-sm font-semibold">Display</h2>
      <p class="text-xs text-text-muted">Saved in this browser only.</p>
    </div>
    <div class="flex flex-wrap items-center gap-x-8 gap-y-3">
      <div>
        <p class="field-label">Theme</p>
        <Segmented label="Theme" value={theme.pref} options={[{ value: 'system', label: 'System' }, { value: 'light', label: 'Light' }, { value: 'dark', label: 'Dark' }]} onchange={(v: ThemePref) => theme.set(v)} />
      </div>
      <Switch id="set-density" label="Compact tables" checked={density.compact} onchange={() => density.toggle()} hint="Shorter rows in the cap table and ledger." />
    </div>
  </section>

  <section class="panel danger space-y-3 p-5" aria-labelledby="danger-h">
    <h2 id="danger-h" class="text-sm font-semibold text-danger">Danger zone</h2>
    <div class="flex flex-wrap items-center gap-3">
      <p class="min-w-0 flex-1 text-sm">Delete {co?.name ?? 'this company'} and its entire ledger, scenarios and imports. This can’t be undone.</p>
      <Button variant="danger" icon={Trash} disabledReason={isAdmin ? null : 'Only an admin can delete a company.'} onclick={() => ((confirmDelete = true), (typed = ''), (typedTouched = false))}>Delete company</Button>
    </div>
  </section>
</div>

{#if confirmDelete && co}
  <Modal title="Delete {co.name}?" alert onclose={() => (confirmDelete = false)} initialFocus="#del-confirm">
    <p class="text-sm">This permanently deletes the company, its ledger, scenarios and imports.</p>
    <TextInput id="del-confirm" label="Type {co.name} to confirm" bind:value={typed} error={typedError} autocomplete="off" class="mt-3" />
    {#snippet actions()}
      <Button onclick={() => (confirmDelete = false)}>Cancel</Button>
      <Button variant="danger" loading={deleting} onclick={remove}>Delete company and its ledger</Button>
    {/snippet}
  </Modal>
{/if}

<style>
  .danger {
    border-color: color-mix(in oklab, var(--color-danger) 35%, var(--color-border));
  }
</style>
