<script lang="ts">
  /** Share class create / edit drawer (F9) with live plain-language summary. */
  import { untrack } from 'svelte';
  import Drawer from '../components/Drawer.svelte';
  import Button from '../components/Button.svelte';
  import TextInput from '../components/TextInput.svelte';
  import NumberInput from '../components/NumberInput.svelte';
  import Select from '../components/Select.svelte';
  import Segmented from '../components/Segmented.svelte';
  import Banner from '../components/Banner.svelte';
  import { api, unwrap, ApiError, ifMatchLedger, noteLedgerVersion, type Schemas } from '../api/client';
  import { fieldErrorText, problemText } from '../api/copy';
  import { invalidate } from '../stores/resource.svelte';
  import { session } from '../stores/session.svelte';
  import { toasts } from '../stores/ui.svelte';
  import { classSummary } from './classSummary';
  import { fmtShares, todayISO } from '../format';
  import { Rational } from '../engine/rational';

  type ShareClass = Schemas['ShareClass'];
  interface Props {
    cid: string;
    edit: ShareClass | null;
    classes: ShareClass[];
    initialKind?: string | null;
    onclose: () => void;
  }
  let { cid, edit, classes, initialKind = null, onclose }: Props = $props();

  const init = untrack(() => ({
    name: edit?.name ?? '',
    kind: (edit?.kind ?? (initialKind === 'option_pool' || initialKind === 'common' ? initialKind : 'preferred')) as Schemas['ShareClassKind'],
    authorized: edit?.authorized ? String(edit.authorized) : '',
    originalIssuePrice: edit?.originalIssuePrice ? Rational.from(edit.originalIssuePrice).toFixed(6).replace(/0+$/, '').replace(/\.$/, '') : '',
    seniority: edit?.seniority ? String(edit.seniority) : '1',
    liquidationMultiple: edit?.liquidationMultiple ?? '1',
    participation: (edit?.participation ?? 'none') as Schemas['Participation'],
    participationCapMultiple: edit?.participationCapMultiple ?? '',
    conversionRatio: edit?.conversionRatio ?? '1',
    underlyingClassId: edit?.underlyingClassId ?? classes.find((c) => c.kind === 'common')?.id ?? '',
    initialReserve: '',
    reserveDate: todayISO(),
  }));
  let f = $state({ ...init });
  let touched = $state<Record<string, boolean>>({});
  let submitted = $state(false);
  let saving = $state(false);
  let serverErr = $state<Record<string, string>>({});
  let formErr = $state<string | null>(null);
  let deleting = $state(false);
  const dirty = $derived(JSON.stringify(f) !== JSON.stringify(init));
  const pref = $derived(f.kind === 'preferred');

  const errs = $derived.by(() => {
    const e: Record<string, string> = {};
    const n = f.name.trim();
    if (!n) e.name = 'Enter a class name, like Series A Preferred.';
    else if (classes.some((c) => c.name.toLowerCase() === n.toLowerCase() && c.id !== edit?.id)) e.name = `A class named ${n} already exists.`;
    if (f.kind === 'option_pool' && !f.underlyingClassId) e.underlyingClassId = 'Choose the common class these options convert into.';
    if (f.kind !== 'option_pool') {
      if (!f.authorized || f.authorized === '0') e.authorized = 'Enter the authorized share count, like 5,000,000.';
      else if (edit && edit.stats.issued > Number(f.authorized)) e.authorized = `${edit.name} already has ${fmtShares(edit.stats.issued)} shares issued. Authorized can’t be lower.`;
    }
    if (pref) {
      if (!f.originalIssuePrice || Rational.from(f.originalIssuePrice || '0').le(0)) e.originalIssuePrice = 'Enter the original issue price per share, like 1.2345.';
      if (!f.seniority || Number(f.seniority) < 1) e.seniority = 'Enter a seniority rank of 1 or more (1 is paid first).';
      const m = f.liquidationMultiple ? Rational.from(f.liquidationMultiple) : null;
      if (!m || m.lt(0) || m.gt(10)) e.liquidationMultiple = 'Enter a multiple between 0 and 10, like 1 or 1.5.';
      if (f.participation === 'capped') {
        const cap = f.participationCapMultiple ? Rational.from(f.participationCapMultiple) : null;
        if (!cap || (m && cap.le(m)) || cap.gt(20)) e.participationCapMultiple = `Enter a cap greater than the liquidation multiple (${m ? m.toFixed(1) : '1.0'}×), like 3.`;
      }
      if (!f.conversionRatio || Rational.from(f.conversionRatio || '0').le(0)) e.conversionRatio = 'Enter a conversion ratio greater than 0, like 1.';
    }
    return { ...e, ...serverErr };
  });
  const show = (k: string) => ((touched[k] || submitted) && errs[k]) || null;
  const blur = (k: string) => () => (touched[k] = true);
  const lpPreview = $derived(pref && edit && f.originalIssuePrice && f.liquidationMultiple ? Rational.from(f.originalIssuePrice).mul(f.liquidationMultiple).mul(edit.stats.issued).toFixed(2) : null);
  const summary = $derived(
    classSummary(
      { kind: f.kind, seniority: Number(f.seniority) || 1, liquidationMultiple: f.liquidationMultiple || '1', participation: f.participation, participationCapMultiple: f.participationCapMultiple || null, conversionRatio: f.conversionRatio || '1' },
      lpPreview,
    ),
  );
  const ranks = $derived([...new Set(classes.filter((c) => c.kind === 'preferred' && c.id !== edit?.id).map((c) => c.seniority ?? 1))].sort((a, b) => a - b));

  async function save() {
    submitted = true;
    if (Object.keys(errs).length) {
      document.querySelector<HTMLElement>('[data-drawer-body] [aria-invalid="true"]')?.focus();
      return;
    }
    saving = true;
    formErr = null;
    const terms: Schemas['ShareClassTerms'] = {
      name: f.name.trim(),
      authorized: f.kind === 'option_pool' ? null : Number(f.authorized),
      ...(pref
        ? {
            originalIssuePrice: f.originalIssuePrice,
            seniority: Number(f.seniority),
            liquidationMultiple: f.liquidationMultiple,
            participation: f.participation,
            participationCapMultiple: f.participation === 'capped' ? f.participationCapMultiple : null,
            conversionRatio: f.conversionRatio,
          }
        : {}),
    };
    try {
      let c: ShareClass;
      if (edit) {
        c = await unwrap(api.PATCH('/companies/{companyId}/share-classes/{shareClassId}', { params: { path: { companyId: cid, shareClassId: edit.id }, header: { 'If-Match': ifMatchLedger(cid) } }, body: terms as Schemas['ShareClassUpdate'] }));
        // ShareClassUpdate's `allOf: [Terms, {type: object, minProperties: 1}]` generates `Terms & Record<string, never>`, which no
        // literal satisfies; `terms` is checked against ShareClassTerms above and narrowed here (reported as a contract issue).
      } else {
        c = await unwrap(
          api.POST('/companies/{companyId}/share-classes', {
            params: { path: { companyId: cid }, header: { 'If-Match': ifMatchLedger(cid) } },
            body: {
              ...terms,
              kind: f.kind,
              ...(f.kind === 'option_pool' ? { underlyingClassId: f.underlyingClassId, initialReserve: f.initialReserve ? Number(f.initialReserve) : 0, reserveDate: f.reserveDate } : {}),
            },
          }),
        );
      }
      session.afterLedgerWrite(cid);
      invalidate(`classes:${cid}`);
      noteLedgerVersion(cid, undefined);
      toasts.success(`Saved ${c.name}.`);
      onclose();
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        const m: Record<string, string> = {};
        for (const x of e.errors) m[x.pointer.replace(/^\//, '')] = fieldErrorText(x, { className: f.name });
        serverErr = m;
      } else formErr = e instanceof ApiError ? problemText(e) : 'Couldn’t save the class.';
    } finally {
      saving = false;
    }
  }
  async function del() {
    if (!edit) return;
    deleting = true;
    try {
      await unwrap(api.DELETE('/companies/{companyId}/share-classes/{shareClassId}', { params: { path: { companyId: cid, shareClassId: edit.id } } }));
      invalidate(`classes:${cid}`);
      toasts.success(`Deleted ${edit.name}.`);
      onclose();
    } catch (e) {
      formErr = e instanceof ApiError && e.code === 'class_in_use' ? `This class is used by ${(e.problem?.params?.count as number) ?? edit.stats.usedByTransactionCount} transactions and can’t be deleted.` : 'Couldn’t delete the class.';
    } finally {
      deleting = false;
    }
  }
</script>

<Drawer title={edit ? edit.name : 'New share class'} subtitle={edit ? 'Edit terms' : undefined} {dirty} {onclose} onsubmit={save}>
  {#snippet banner()}
    {#if edit && edit.stats.usedByTransactionCount > 0}
      <div class="px-5 pt-3"><Banner tone="warn">Changing terms affects every model and waterfall that uses {edit.name}. The ledger itself is unchanged.</Banner></div>
    {/if}
  {/snippet}
  <form class="grid gap-4" novalidate onsubmit={(e) => (e.preventDefault(), save())}>
    {#if formErr}<p class="banner banner-danger text-sm" role="alert">{formErr}</p>{/if}
    <TextInput id="cl-name" label="Name" required bind:value={f.name} error={show('name')} onblur={blur('name')} oninput={() => (serverErr = {})} />
    {#if !edit}
      <div>
        <span class="field-label">Kind <span class="req">(required)</span></span>
        <Segmented label="Kind" bind:value={f.kind} options={[{ value: 'common', label: 'Common' }, { value: 'preferred', label: 'Preferred' }, { value: 'option_pool', label: 'Option pool' }]} />
      </div>
    {/if}
    {#if f.kind === 'option_pool'}
      <Select id="cl-under" label="Underlying class" required bind:value={f.underlyingClassId} placeholder="Choose a common class" options={classes.filter((c) => c.kind === 'common').map((c) => ({ value: c.id, label: c.name }))} error={show('underlyingClassId')} />
      {#if !edit}
        <div class="grid grid-cols-2 gap-3">
          <NumberInput id="cl-reserve" label="Initial reserve" kind="shares" suffix="shares" bind:value={f.initialReserve} hint="Recorded as a dated pool authorization." />
          <TextInput id="cl-rdate" label="Reserve date" type="date" bind:value={f.reserveDate} />
        </div>
      {:else}
        <p class="text-sm text-text-muted">Pool size: <span class="num text-text">{fmtShares(edit.stats.reserved)}</span> reserved. Increase it with an “Increase option pool” ledger entry.</p>
      {/if}
    {:else}
      <NumberInput id="cl-auth" label="Authorized shares" kind="shares" suffix="shares" required bind:value={f.authorized} error={show('authorized')} onblur={blur('authorized')} />
    {/if}
    {#if pref}
      <p class="caps-label mt-1">Preference terms</p>
      <div class="grid grid-cols-2 gap-3">
        <NumberInput id="cl-oip" label="Original issue price" kind="price" required bind:value={f.originalIssuePrice} error={show('originalIssuePrice')} onblur={blur('originalIssuePrice')} />
        <NumberInput id="cl-sen" label="Seniority" kind="int" required bind:value={f.seniority} error={show('seniority')} onblur={blur('seniority')} hint={ranks.length ? `Existing ranks: ${ranks.join(', ')}. 1 is paid first; equal = pari passu.` : '1 is paid first; equal numbers are pari passu.'} />
      </div>
      <div class="grid grid-cols-2 gap-3">
        <NumberInput id="cl-mult" label="Liquidation multiple" kind="multiple" bind:value={f.liquidationMultiple} error={show('liquidationMultiple')} onblur={blur('liquidationMultiple')} />
        <NumberInput id="cl-ratio" label="Conversion ratio" kind="multiple" suffix=":1" bind:value={f.conversionRatio} error={show('conversionRatio')} onblur={blur('conversionRatio')} hint="Common shares received per preferred share on conversion." />
      </div>
      <div>
        <span class="field-label">Participation</span>
        <Segmented label="Participation" bind:value={f.participation} options={[{ value: 'none', label: 'Non-participating' }, { value: 'full', label: 'Participating' }, { value: 'capped', label: 'Participating with cap' }]} />
      </div>
      {#if f.participation === 'capped'}
        <NumberInput id="cl-cap" label="Participation cap" kind="multiple" required bind:value={f.participationCapMultiple} error={show('participationCapMultiple')} onblur={blur('participationCapMultiple')} hint="Total return multiple of the original issue price, including the preference." />
      {/if}
    {/if}
    <div class="rounded-md border border-trace-line/50 bg-trace-soft/50 px-3 py-2.5" aria-live="polite">
      <p class="caps-label !text-trace">In plain words</p>
      <p class="mt-1 text-sm">{summary}</p>
    </div>
    {#if edit}
      <div class="mt-4 border-t border-border pt-4">
        <p class="caps-label">Danger zone</p>
        <div class="mt-2"><Button variant="danger" loading={deleting} disabledReason={edit.stats.usedByTransactionCount > 0 ? `This class is used by ${edit.stats.usedByTransactionCount} transactions and can’t be deleted.` : null} onclick={del}>Delete class</Button></div>
        {#if edit.stats.usedByTransactionCount > 0}<p class="field-hint">This class is used by {edit.stats.usedByTransactionCount} transactions and can’t be deleted.</p>{/if}
      </div>
    {/if}
  </form>
  {#snippet footer()}
    <Button onclick={onclose}>Cancel</Button>
    <Button variant="primary" loading={saving} loadingLabel="Saving…" kbd="⌘↵" onclick={save}>{edit ? 'Save terms' : 'Create class'}</Button>
  {/snippet}
</Drawer>
