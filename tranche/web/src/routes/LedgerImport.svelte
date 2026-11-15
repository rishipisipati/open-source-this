<script lang="ts">
  /** CSV import wizard (flows F14.2): Upload → Map columns → Validate (dry run) → Confirm & import. */
  import UploadCloud from '@lucide/svelte/icons/cloud-upload';
  import Download from '@lucide/svelte/icons/download';
  import FileText from '@lucide/svelte/icons/file-text';
  import Check from '@lucide/svelte/icons/check';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Button from '../lib/components/Button.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import Select from '../lib/components/Select.svelte';
  import Checkbox from '../lib/components/Checkbox.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Spinner from '../lib/components/Spinner.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import { api, unwrap, unwrapWithResponse, ApiError, newIdempotencyKey, downloadText, toCsv, parseImportCsv, type Schemas } from '../lib/api/client';
  import { fieldErrorText, problemText } from '../lib/api/copy';
  import { session } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts, announcer } from '../lib/stores/ui.svelte';
  import { invalidate } from '../lib/stores/resource.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { grid } from '../lib/grid';
  import { txMeta, type TxType } from '../lib/txtypes';
  import { fmtShares, slugify, plural } from '../lib/format';

  type Field = Schemas['ImportField'];
  type Upload = Schemas['ImportUpload'];
  type Validation = Schemas['ImportValidation'];
  type DateFmt = 'YYYY-MM-DD' | 'MM/DD/YYYY' | 'DD/MM/YYYY';

  const cid = $derived(router.route.params.cid as string);
  $effect(() => page.set({ crumbs: [{ label: session.company?.name ?? '' }, { label: 'Ledger', href: cpath(cid, '/ledger') }, { label: 'Import CSV' }], title: 'Import CSV' }));

  const FIELDS: Field[] = [
    'seq', 'date', 'type', 'stakeholder', 'stakeholder_external_id', 'stakeholder_type', 'counterparty', 'counterparty_external_id', 'share_class', 'quantity', 'price_per_share', 'amount',
    'grant_ref', 'safe_ref', 'strike_price', 'vesting_start', 'vesting_months', 'cliff_months', 'vesting_frequency', 'expiration_date', 'option_type', 'valuation_cap', 'discount',
    'conversion_price', 'reason', 'return_to_pool', 'certificate_id', 'ref', 'status', 'void_reason', 'note',
  ];
  const LABEL = (f: string) => f.replace(/_/g, ' ');
  const STEPS = ['Upload', 'Map columns', 'Validate', 'Confirm & import'];

  let step = $state(0);
  let file = $state<File | null>(null);
  let rows = $state<string[][]>([]);
  let fileError = $state<string | null>(null);
  let uploading = $state(false);
  let upload = $state<Upload | null>(null);
  let netError = $state<ApiError | null>(null);

  // Mapping survives re-upload (by header name).
  let mapping = $state<Record<number, Field | ''>>({});
  let keptByHeader: Record<string, Field | ''> = {};
  let dateFormat = $state<DateFmt | ''>('');
  let createStakeholders = $state(true);
  let createShareClasses = $state(false);
  let importVoided = $state(false);
  let mapAttempted = $state(false);
  let serverMapErrors = $state<string[]>([]);

  let validating = $state(false);
  let validation = $state<Validation | null>(null);
  let etag = '';
  let filter = $state<'error' | 'warning' | 'all'>('error');
  let committing = $state(false);
  let conflict = $state(false);
  let idemKey = '';

  const TEMPLATE_HEADER = 'seq,date,type,stakeholder,stakeholder_external_id,stakeholder_type,counterparty,counterparty_external_id,share_class,quantity,price_per_share,amount,grant_ref,safe_ref,strike_price,vesting_start,vesting_months,cliff_months,vesting_frequency,expiration_date,option_type,valuation_cap,discount,conversion_price,reason,return_to_pool,certificate_id,ref,status,void_reason,note';
  function downloadTemplate() {
    downloadText('tranche_ledger_template.csv', `${TEMPLATE_HEADER}\n1,2024-01-15,issue_shares,Maya Okafor,,founder,,,Common,4000000,0.0001,,,,,,,,,,,,,,,,CS-1,r1,active,,Founder shares\n`);
  }

  async function pick(f: File | null | undefined) {
    fileError = null;
    netError = null;
    if (!f) return;
    if (!/\.csv$/i.test(f.name) && f.type !== 'text/csv') return void (fileError = 'Choose a .csv file.');
    if (f.size > 10 * 1024 * 1024) return void (fileError = `This file is ${(f.size / 1024 / 1024).toFixed(1)} MB. The limit is 10 MB — split it into smaller files.`);
    if (f.size === 0) return void (fileError = 'This file is empty.');
    let text: string;
    try {
      text = new TextDecoder('utf-8', { fatal: true }).decode(await f.arrayBuffer());
    } catch {
      return void (fileError = 'We couldn’t read this file as UTF-8 CSV. Re-save it as ‘CSV UTF-8’ and try again.');
    }
    rows = parseImportCsv(text);
    file = f;
    uploading = true;
    announcer.say(`Uploading ${f.name}…`);
    try {
      const fd = new FormData();
      fd.append('file', f, f.name);
      const up = await unwrap(api.POST('/companies/{companyId}/imports', { params: { path: { companyId: cid } }, body: { file: '' }, bodySerializer: () => fd }));
      upload = up;
      const m: Record<number, Field | ''> = {};
      for (const c of up.columns) m[c.index] = keptByHeader[c.header] ?? c.suggestedField ?? '';
      mapping = m;
      dateFormat = up.dateFormat.ambiguous ? '' : (up.dateFormat.detected ?? '');
      validation = null;
      step = 1;
      announcer.say(`Read ${up.rowCount} rows. Map your columns.`);
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        const code = e.errors[0]?.code ?? e.code;
        fileError =
          code === 'file_empty' ? 'This file is empty.' : code === 'not_utf8' ? 'We couldn’t read this file as UTF-8 CSV. Re-save it as ‘CSV UTF-8’ and try again.' : code === 'too_many_rows' ? 'This file has more than 10,000 rows. Split it into smaller files.' : 'Choose a .csv file.';
      } else if (e instanceof ApiError && e.status === 413) fileError = `This file is ${(f.size / 1024 / 1024).toFixed(1)} MB. The limit is 10 MB — split it into smaller files.`;
      else netError = e instanceof ApiError ? e : new ApiError(0, null, null);
    } finally {
      uploading = false;
    }
  }

  const mapErrors = $derived.by(() => {
    const out: string[] = [];
    const used = new Map<string, string[]>();
    for (const c of upload?.columns ?? []) {
      const f = mapping[c.index];
      if (f) used.set(f, [...(used.get(f) ?? []), c.header]);
    }
    for (const f of ['date', 'type', 'stakeholder'] as const) if (!used.has(f)) out.push(`Map a column to ${LABEL(f)} — it’s required.`);
    if (!used.has('quantity') && !used.has('amount')) out.push('Map a column to quantity or amount — one is required.');
    for (const [f, cols] of used) if (cols.length > 1) out.push(`${LABEL(f)} is mapped twice (${cols.join(', ')}). Map it once.`);
    if (!dateFormat) out.push('Some dates could be either day-first or month-first. Pick the format your file uses.');
    return [...out, ...serverMapErrors];
  });

  async function runValidate() {
    mapAttempted = true;
    serverMapErrors = [];
    if (mapErrors.length || !upload || !dateFormat) return;
    for (const c of upload.columns) keptByHeader[c.header] = mapping[c.index] ?? '';
    validating = true;
    conflict = false;
    announcer.say(`Checking ${upload.rowCount} rows…`);
    try {
      const { data, response } = await unwrapWithResponse(
        api.POST('/companies/{companyId}/imports/{importId}/validate', {
          params: { path: { companyId: cid, importId: upload.importId } },
          body: {
            mapping: upload.columns.filter((c) => mapping[c.index]).map((c) => ({ columnIndex: c.index, field: mapping[c.index] as Field })),
            dateFormat,
            createStakeholders,
            createShareClasses,
            importVoidedRows: importVoided,
          },
        }),
      );
      validation = data;
      etag = response.headers.get('ETag') ?? `"${data.ledgerVersion}"`;
      idemKey = newIdempotencyKey();
      filter = data.summary.errorRows > 0 ? 'error' : 'all';
      step = 2;
      announcer.say(`${data.summary.okRows} rows ready, ${data.summary.errorRows} with errors.`);
    } catch (e) {
      if (e instanceof ApiError && e.status === 422 && e.errors.length) serverMapErrors = e.errors.map((x) => fieldErrorText(x));
      else toasts.error(e instanceof ApiError ? problemText(e, 'the validation') : 'Couldn’t validate the file.');
    } finally {
      validating = false;
    }
  }

  const issues = $derived((validation?.issues ?? []).filter((i) => filter === 'all' || (i.severity ?? 'error') === filter));
  const errCount = $derived(validation?.summary.errorRows ?? 0);

  function downloadErrors() {
    if (!validation || !rows.length) return;
    const byLine = new Map<number, string[]>();
    for (const i of validation.issues) if (i.line) byLine.set(i.line, [...(byLine.get(i.line) ?? []), `${i.column ? `${i.column}: ` : ''}${fieldErrorText(i)}`]);
    const [head, ...body] = rows;
    const out = [[...(head ?? []), 'error'], ...body.map((r, k) => [...r, (byLine.get(k + 2) ?? []).join(' | ')]).filter((r) => r[r.length - 1])];
    downloadText(`${slugify(file?.name.replace(/\.csv$/i, '') ?? 'import')}_errors.csv`, toCsv(out));
  }

  async function commit() {
    if (!upload || !validation) return;
    committing = true;
    conflict = false;
    try {
      const res = await unwrap(
        api.POST('/companies/{companyId}/imports/{importId}/commit', { params: { path: { companyId: cid, importId: upload.importId }, header: { 'If-Match': etag, 'Idempotency-Key': idemKey } } }),
      );
      session.afterLedgerWrite(cid);
      invalidate(`tx:${cid}`, `captable:${cid}`, `stakeholders:${cid}`, `classes:${cid}`);
      toasts.success(`Imported ${plural(res.createdTransactions, 'transaction')}.`);
      await router.navigate(cpath(cid, `/ledger?imported=${res.importId}&n=${res.createdTransactions}&on=${res.committedAt.slice(0, 10)}`));
    } catch (e) {
      if (e instanceof ApiError && e.status === 412) conflict = true;
      else toasts.error(e instanceof ApiError ? problemText(e, 'the import') : 'Couldn’t import the file.');
    } finally {
      committing = false;
    }
  }
  let dragOver = $state(false);
</script>

<div class="mx-auto max-w-[1100px] space-y-4 px-6 py-5">
  <PageHeader title="Import CSV" overline="Ledger">
    {#snippet sub()}Bring a spreadsheet ledger into Tranche. Rows are checked against the current ledger before anything is written.{/snippet}
    {#snippet actions()}<Button icon={Download} onclick={downloadTemplate}>Download template CSV</Button>{/snippet}
  </PageHeader>

  <ol aria-label="Import steps" class="steps">
    {#each STEPS as s, i (s)}
      <li aria-current={i === step ? 'step' : undefined} class="{i < step ? 'done' : ''} {i === step ? 'current' : ''}">
        <span class="n" aria-hidden="true">{#if i < step}<Check size={12} strokeWidth={2.4} />{:else}{i + 1}{/if}</span>
        <span>{s}</span>{#if i < step}<span class="vh"> (completed)</span>{/if}
      </li>
    {/each}
  </ol>

  {#if netError}
    <ErrorCard what="the upload" error={netError} onretry={() => file && pick(file)} overviewHref={cpath(cid)} />
  {:else if step === 0}
    <section class="panel p-5" aria-labelledby="up-h">
      <h2 id="up-h" class="text-sm font-semibold">Upload your ledger</h2>
      <input id="csv-file" type="file" accept=".csv,text/csv" class="vh" aria-describedby={fileError ? 'csv-file-error' : undefined} aria-invalid={!!fileError} onchange={(e) => pick(e.currentTarget.files?.[0])} />
      <label
        for="csv-file"
        class="drop mt-3 {dragOver ? 'over' : ''}"
        ondragover={(e) => {
          e.preventDefault();
          dragOver = true;
        }}
        ondragleave={() => (dragOver = false)}
        ondrop={(e) => {
          e.preventDefault();
          dragOver = false;
          void pick(e.dataTransfer?.files[0]);
        }}
      >
        {#if uploading}
          <Spinner /><span class="text-sm">Reading {file?.name}…</span>
        {:else}
          <UploadCloud size={28} strokeWidth={1.4} aria-hidden="true" class="text-text-muted" />
          <span class="text-sm font-semibold">Drop a .csv file here, or <span class="text-accent underline">choose a file</span></span>
          <span class="text-xs text-text-muted">UTF-8, up to 10 MB and 10,000 rows. Use the template’s columns for the best automatic mapping.</span>
        {/if}
      </label>
      {#if fileError}<p id="csv-file-error" class="field-error mt-2" role="alert">{fileError}</p>{/if}
    </section>
  {:else if step === 1 && upload}
    <section class="panel" aria-labelledby="map-h">
      <header class="flex flex-wrap items-center gap-3 px-5 pt-4 pb-3">
        <FileText size={16} aria-hidden="true" class="text-text-muted" />
        <h2 id="map-h" class="text-sm font-semibold">Map columns</h2>
        <span class="text-xs text-text-muted">{upload.fileName} · {plural(upload.rowCount, 'row')} · {upload.columns.length} columns</span>
      </header>
      {#if mapAttempted && mapErrors.length}
        <div class="banner banner-danger mx-5 mb-3" role="alert">
          <p class="font-semibold">Fix {plural(mapErrors.length, 'problem')} to continue</p>
          <ul class="mt-1 list-disc pl-5 text-sm">{#each mapErrors as m (m)}<li>{m}</li>{/each}</ul>
        </div>
      {/if}
      <table class="tbl">
        <caption class="vh">Map each column in your file to a ledger field</caption>
        <thead><tr><th scope="col">Your column</th><th scope="col">Sample values</th><th scope="col" class="w-[16rem]">Maps to</th></tr></thead>
        <tbody>
          {#each upload.columns as c (c.index)}
            <tr>
              <td class="font-semibold">{c.header}</td>
              <td class="muted"><span class="num truncate text-xs">{c.samples.join(' · ') || '—'}</span></td>
              <td>
                <label class="vh" for="map-{c.index}">Map {c.header} to</label>
                <select id="map-{c.index}" class="input input-sm w-full" value={mapping[c.index] ?? ''} onchange={(e) => (mapping = { ...mapping, [c.index]: e.currentTarget.value as Field | '' })}>
                  <option value="">Ignore</option>
                  {#each FIELDS as f (f)}<option value={f}>{LABEL(f)}</option>{/each}
                </select>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
      <div class="grid gap-4 border-t border-border p-5 sm:grid-cols-2">
        <Select
          id="date-format"
          label="Date format"
          required
          bind:value={dateFormat}
          placeholder="Choose a format"
          options={[{ value: 'YYYY-MM-DD', label: 'YYYY-MM-DD (2024-06-01)' }, { value: 'MM/DD/YYYY', label: 'MM/DD/YYYY (06/01/2024)' }, { value: 'DD/MM/YYYY', label: 'DD/MM/YYYY (01/06/2024)' }]}
          hint={upload.dateFormat.ambiguous ? 'Some dates could be either day-first or month-first. Pick the format your file uses.' : 'Detected from your file.'}
          error={mapAttempted && !dateFormat ? 'Pick the date format your file uses.' : null}
        />
        <div class="space-y-2">
          <Checkbox id="opt-sh" label="Create stakeholders that don’t exist" bind:checked={createStakeholders} />
          <Checkbox id="opt-cls" label="Create share classes that don’t exist" bind:checked={createShareClasses} hint="Off: a row with an unknown class is an error." />
          <Checkbox id="opt-void" label="Import voided rows as voided" bind:checked={importVoided} />
        </div>
      </div>
      <footer class="flex justify-between gap-2 border-t border-border px-5 py-3">
        <Button icon={ArrowLeft} onclick={() => (step = 0)}>Re-upload</Button>
        <Button variant="primary" loading={validating} loadingLabel="Checking {upload.rowCount} rows…" onclick={runValidate}>Validate {plural(upload.rowCount, 'row')}</Button>
      </footer>
    </section>
  {:else if step === 2 && validation && upload}
    {@const sm = validation.summary}
    <section class="panel" aria-labelledby="val-h">
      <header class="px-5 pt-4 pb-3">
        <h2 id="val-h" class="text-sm font-semibold">Dry run</h2>
        <p class="mt-1 text-sm" role="status">
          <span class="num font-semibold">{sm.okRows}</span> rows ready · <span class="num font-semibold {sm.errorRows ? 'text-danger' : ''}">{sm.errorRows}</span> rows with errors · <span class="num">{sm.warningCount}</span> warnings · <span class="num">{sm.newStakeholders.length}</span> new stakeholders{sm.skippedRows ? ` · ${sm.skippedRows} voided rows skipped` : ''}
        </p>
      </header>
      {#if validation.issues.length}
        <div class="flex flex-wrap items-center gap-3 border-t border-border px-5 py-2.5">
          <Segmented compact label="Show" bind:value={filter} options={[{ value: 'error', label: 'Errors' }, { value: 'warning', label: 'Warnings' }, { value: 'all', label: 'All issues' }]} />
          <Button size="sm" icon={Download} class="ml-auto" onclick={downloadErrors}>Download errors CSV</Button>
        </div>
        <div class="max-h-[420px] overflow-auto">
          <table class="tbl dense" role="grid" aria-label="Import issues" use:grid={{}}>
            <thead><tr><th scope="col" class="r w-16">Line</th><th scope="col" class="w-36">Column</th><th scope="col">Problem</th></tr></thead>
            <tbody>
              {#each issues as i, k (k)}
                <tr data-row tabindex="-1">
                  <td class="r num">{i.line ?? '—'}</td>
                  <td>{i.column ?? '—'}</td>
                  <td><span class="tag {(i.severity ?? 'error') === 'error' ? 'tag-danger' : 'tag-warn'} mr-2">{(i.severity ?? 'error') === 'error' ? 'Error' : 'Warning'}</span>Line {i.line}{i.column ? `, ${i.column}` : ''}: {fieldErrorText(i)}</td>
                </tr>
              {:else}
                <tr><td colspan="3" class="muted py-6 text-center">Nothing to show for this filter.</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
      <footer class="flex flex-wrap items-center justify-between gap-2 border-t border-border px-5 py-3">
        <Button icon={ArrowLeft} onclick={() => (step = 1)}>Back to mapping</Button>
        {#if errCount > 0}
          <span class="flex items-center gap-3">
            <span class="text-xs text-text-muted">Edit your file and upload it again — we’ll keep your column mapping.</span>
            <Button onclick={() => (step = 0)}>Re-upload</Button>
            <Button variant="primary" disabledReason="Fix the errors in your file first.">Fix {plural(errCount, 'error')} to continue</Button>
          </span>
        {:else}
          <Button variant="primary" onclick={() => (step = 3)}>Continue</Button>
        {/if}
      </footer>
    </section>
  {:else if step === 3 && validation && upload}
    {@const sm = validation.summary}
    <section class="panel space-y-4 p-5" aria-labelledby="conf-h">
      <h2 id="conf-h" class="text-sm font-semibold">Confirm import</h2>
      {#if conflict}
        <div class="banner banner-danger" role="alert">
          The ledger changed during import. Re-run validation to continue.
          <button type="button" class="ml-1 font-semibold underline" onclick={runValidate}>Re-validate</button>
        </div>
      {/if}
      <div class="grid gap-4 sm:grid-cols-3">
        <div>
          <h3 class="caps-label">Transactions</h3>
          <ul class="mt-1 space-y-0.5 text-sm">
            {#each Object.entries(sm.byType) as [t, n] (t)}<li class="flex justify-between gap-3"><span>{txMeta(t as TxType).label}</span><span class="num">{n}</span></li>{/each}
          </ul>
        </div>
        <div>
          <h3 class="caps-label">New stakeholders</h3>
          <p class="mt-1 text-sm">{sm.newStakeholders.length ? sm.newStakeholders.join(', ') : 'None'}</p>
          {#if sm.newShareClasses.length}<h3 class="caps-label mt-3">New share classes</h3><p class="mt-1 text-sm">{sm.newShareClasses.join(', ')}</p>{/if}
        </div>
        <div>
          <h3 class="caps-label">Fully diluted</h3>
          <p class="kpi-value mt-1 text-[22px]"><span class="text-text-muted">{fmtShares(validation.preview.fdSharesBefore)}</span> → {fmtShares(validation.preview.fdSharesAfter)}</p>
        </div>
      </div>
      <p class="text-xs text-text-muted">All rows are written in one step: either every row imports or none do. You can undo the import from the ledger afterwards.</p>
      <div class="flex justify-between gap-2">
        <Button icon={ArrowLeft} onclick={() => (step = 2)}>Back</Button>
        <Button variant="primary" loading={committing} loadingLabel="Importing…" onclick={commit}>Import {plural(sm.okRows, 'transaction')}</Button>
      </div>
      {#if committing && sm.okRows > 1000}<div role="progressbar" aria-label="Importing" aria-busy="true" class="h-1.5 overflow-hidden rounded-full bg-surface-sunken"><div class="skel h-full w-1/2"></div></div>{/if}
    </section>
  {/if}
  <p class="text-xs text-text-muted">Uploaded files are kept for 24 hours for validation, then deleted.</p>
</div>

<style>
  .steps {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 22px;
    font-size: var(--text-sm);
    color: var(--color-text-muted);
  }
  .steps li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .steps .n {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 999px;
    border: 1px solid var(--color-border-strong);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .steps .current {
    color: var(--color-text);
    font-weight: 600;
  }
  .steps .current .n {
    background: var(--color-accent);
    border-color: var(--color-accent);
    color: var(--color-accent-contrast);
  }
  .steps .done .n {
    background: var(--color-accent-soft);
    border-color: transparent;
    color: var(--color-accent);
  }
  .drop {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 200px;
    border: 1.5px dashed var(--color-border-strong);
    border-radius: var(--radius-md);
    background: var(--color-surface-sunken);
    cursor: pointer;
    text-align: center;
    padding: 24px;
  }
  .drop:hover,
  .drop.over {
    border-color: var(--color-accent);
    background: var(--color-accent-soft);
  }
  :global(#csv-file:focus-visible) + .drop {
    box-shadow: var(--shadow-focus);
  }
</style>
