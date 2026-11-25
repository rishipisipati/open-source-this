<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, reason, ApiError } from '../lib/api/client';
  import type { Doc, PrivilegeBasis, PrivilegeDocPage, PrivilegeDocRow, PrivilegeLogLine, Privileged, Why } from '../lib/api/types';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { BASIS_LONG, docLabel, RULE_LABEL, who } from '../lib/coding';
  import { date, int } from '../lib/format';
  import Tabs from '../lib/components/Tabs.svelte';
  import Table from '../lib/components/Table.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import Button from '../lib/components/Button.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import CodeChips from '../lib/components/CodeChips.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import WhyPanel from '../lib/review/WhyPanel.svelte';
  import DocBody from '../lib/review/DocBody.svelte';

  // Privilege: confirm or clear suggestions, keep the privilege log. Winnow suggests; reviewing lawyers decide.
  type TabV = 'suggested' | 'confirmed' | 'log';
  let tab = $state<TabV>('suggested');
  let pages = $state<Record<'suggested' | 'confirmed', PrivilegeDocPage | null>>({ suggested: null, confirmed: null });
  let errors = $state<Record<string, string | null>>({});
  let log = $state<PrivilegeLogLine[] | null>(null);
  let cellErr = $state<Record<number, string>>({});
  let open = $state<PrivilegeDocRow | null>(null);
  let odoc = $state<Doc | null>(null);
  let owhy = $state<Why | null>(null);
  let oerr = $state<string | null>(null);
  let acting = $state(false);

  async function loadDocs(s: 'suggested' | 'confirmed') {
    errors[s] = null;
    try {
      pages[s] = await unwrap(api.GET('/api/privilege/documents', { params: { query: { status: s, limit: 200 } } }));
    } catch (e) {
      errors[s] = reason(e);
    }
  }
  async function loadLog() {
    errors.log = null;
    try {
      const r = await unwrap(api.GET('/api/privilege/log', { params: { query: { format: 'json' } } }));
      log = Array.isArray(r) ? r : [];
    } catch (e) {
      errors.log = reason(e);
    }
  }
  onMount(() => {
    void loadDocs('suggested');
    void loadDocs('confirmed');
    void loadLog();
  });

  async function openRow(r: PrivilegeDocRow) {
    open = r;
    odoc = null;
    owhy = null;
    oerr = null;
    try {
      const [d, w] = await Promise.all([
        unwrap(api.GET('/api/documents/{id}', { params: { path: { id: r.doc_id } } })),
        unwrap(api.GET('/api/documents/{id}/why', { params: { path: { id: r.doc_id } } })),
      ]);
      if (open?.doc_id !== r.doc_id) return;
      odoc = d;
      owhy = w;
    } catch (e) {
      oerr = reason(e);
    }
  }

  async function decide(p: Privileged) {
    if (!open || !odoc) return;
    const r = open;
    const d = odoc;
    acting = true;
    try {
      await unwrap(
        api.PUT('/api/documents/{id}/codes', {
          params: { path: { id: r.doc_id } },
          body: { responsive: d.codes.responsive, privileged: p, hot: d.codes.hot, note: d.codes.note, tags: d.codes.tags, apply_to_family: false, version: d.codes.version },
        }),
      );
      toasts.success(p ? `Confirmed ${docLabel(r.doc_id)} privileged · ${p === 'attorney_client' ? 'AC' : 'WP'}` : `Marked ${docLabel(r.doc_id)} not privileged`);
      open = null;
      void loadDocs('suggested');
      void loadDocs('confirmed');
      void loadLog();
    } catch (e) {
      toasts.error(`Couldn't update ${docLabel(r.doc_id)}. ${e instanceof ApiError && e.status === 409 ? 'Someone else coded it first; reopen it.' : reason(e)}`);
    } finally {
      acting = false;
    }
  }

  async function patchLine(line: PrivilegeLogLine, change: { basis?: PrivilegeBasis; description?: string }) {
    const before = line;
    const id = line.document_id;
    delete cellErr[id];
    log = (log ?? []).map((l) => (l.document_id === id ? { ...l, ...change } : l));
    try {
      const updated = await unwrap(api.PATCH('/api/privilege/log/{docId}', { params: { path: { docId: id } }, body: { ...change, version: line.version } }));
      log = (log ?? []).map((l) => (l.document_id === id ? updated : l));
    } catch (e) {
      log = (log ?? []).map((l) => (l.document_id === id ? before : l));
      cellErr[id] = `Not saved: ${e instanceof ApiError && e.status === 409 ? 'someone else edited this line; reload to see it.' : reason(e)}`;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (!open || !odoc || isTyping(e) || e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === 'a') decide('attorney_client');
    else if (e.key === 'w') decide('work_product');
    else if (e.key === 'x') decide(null);
    else return;
    e.preventDefault();
  }

  const cols = [
    { key: 'doc_id', label: 'Doc id', sortable: true },
    { key: 'date', label: 'Date', sortable: true },
    { key: 'from', label: 'From', value: (r: PrivilegeDocRow) => who(r.from) },
    { key: 'subject', label: 'Subject' },
    { key: 'rules', label: 'Rule hits' },
    { key: 'codes', label: 'Current code' },
  ];
</script>

<svelte:window {onkeydown} />

<div class="flex min-h-0 flex-1 flex-col gap-3 px-6 py-4">
  <div class="flex items-baseline gap-3">
    <h1 class="text-lg font-semibold">Privilege</h1>
    <p class="text-xs text-ink-3">Rule hits are suggestions. Reviewing lawyers confirm or clear each one.</p>
  </div>
  <Tabs
    label="Privilege views"
    idPrefix="priv"
    bind:value={tab}
    tabs={[
      { value: 'suggested', label: 'Possibly privileged', count: pages.suggested?.total },
      { value: 'confirmed', label: 'Confirmed', count: pages.confirmed?.total },
      { value: 'log', label: 'Privilege log', count: log?.length },
    ]}
  />
  <div id="priv-panel-{tab}" role="tabpanel" aria-labelledby="priv-tab-{tab}" class="min-h-0 flex-1 overflow-auto">
    {#if tab !== 'log'}
      {@const s = tab}
      {#if errors[s]}
        <ErrorState message={errors[s] ?? ''} onretry={() => loadDocs(s)} />
      {:else}
        <div aria-busy={!pages[s]}>
          <Table
            caption={s === 'suggested' ? 'Possibly privileged documents' : 'Confirmed privileged documents'}
            columns={cols}
            rows={pages[s]?.items ?? []}
            key={(r) => r.doc_id}
            loading={!pages[s]}
            empty={s === 'suggested' ? 'No open suggestions.' : 'No documents are confirmed privileged yet.'}
            onrowclick={openRow}
            selected={open?.doc_id}
          >
            {#snippet row(r)}
              <td class="num font-mono text-xs">{docLabel(r.doc_id)}</td>
              <td class="num font-mono text-xs">{date(r.date)}</td>
              <td class="max-w-[200px] truncate">{who(r.from)}</td>
              <td class="max-w-[360px] truncate">{r.subject}</td>
              <td><span class="flex flex-wrap gap-1">{#each r.rules as rule (rule)}<span class="rounded-sm border border-dotted border-line-strong px-1 font-mono text-2xs text-ink-2">{RULE_LABEL[rule] ?? rule}</span>{/each}</span></td>
              <td><CodeChips codes={r.codes} /></td>
            {/snippet}
          </Table>
        </div>
        <p class="mt-2 text-xs text-ink-3"><Kbd>↑</Kbd>/<Kbd>↓</Kbd> rows · <Kbd>Enter</Kbd> open · in the drawer <Kbd>a</Kbd> / <Kbd>w</Kbd> confirm basis, <Kbd>x</Kbd> not privileged</p>
      {/if}
    {:else if errors.log}
      <ErrorState message={errors.log} onretry={loadLog} />
    {:else if !log}
      <div aria-busy="true"><SkeletonRows rows={10} cols={5} /></div>
    {:else if log.length === 0}
      <EmptyState message="Confirm privileged documents to build the log." />
    {:else}
      <div class="mb-2 flex items-center justify-between">
        <p class="text-xs text-ink-2"><svg class="mr-1 inline" width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true"><rect x="3" y="7" width="10" height="7" rx="1.5" stroke="currentColor" stroke-width="1.5"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" stroke="currentColor" stroke-width="1.5"/></svg>Date, author and recipients come from the document and are read-only.</p>
        <a class="u-btn u-btn-secondary h-8 px-3" href="/api/privilege/log?format=csv" download="privilege_log.csv">Export privilege log (CSV)</a>
      </div>
      <table class="u-table" role="grid" aria-label="Privilege log">
        <thead><tr><th>Doc id</th><th>Date</th><th>Author</th><th>Recipients</th><th>Basis</th><th>Description</th></tr></thead>
        <tbody>
          {#each log as l (l.document_id)}
            <tr>
              <td class="num font-mono text-xs">{docLabel(l.document_id)}</td>
              <td class="num font-mono text-xs text-ink-2">{date(l.date)}</td>
              <td class="max-w-[200px] truncate text-ink-2">{l.author}</td>
              <td class="max-w-[220px] truncate text-ink-2">{l.recipients.join('; ')}</td>
              <td>
                <label class="sr-only" for="basis-{l.document_id}">Basis for {docLabel(l.document_id)}</label>
                <select id="basis-{l.document_id}" class="u-input u-select h-7" value={l.basis} onchange={(e) => patchLine(l, { basis: e.currentTarget.value as PrivilegeBasis })}>
                  <option value="attorney_client">{BASIS_LONG.attorney_client}</option>
                  <option value="work_product">{BASIS_LONG.work_product}</option>
                </select>
              </td>
              <td class="w-[40%] py-1">
                <label class="sr-only" for="desc-{l.document_id}">Description for {docLabel(l.document_id)}</label>
                <input
                  id="desc-{l.document_id}"
                  class="u-input h-7 w-full {cellErr[l.document_id] ? 'u-invalid' : ''}"
                  value={l.description}
                  maxlength="300"
                  aria-describedby={cellErr[l.document_id] ? `desc-err-${l.document_id}` : undefined}
                  onblur={(e) => { if (e.currentTarget.value !== l.description) void patchLine(l, { description: e.currentTarget.value }); }}
                  onkeydown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); }}
                />
                {#if cellErr[l.document_id]}<p id="desc-err-{l.document_id}" class="mt-0.5 text-xs text-danger-ink" role="alert">{cellErr[l.document_id]}</p>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
  <p class="text-center text-xs text-ink-3">Winnow suggests. Reviewing lawyers decide.</p>
</div>

<Drawer open={!!open} title={open ? docLabel(open.doc_id) : ''} width={560} onclose={() => (open = null)}>
  {#if oerr}
    <ErrorState message={oerr} onretry={() => open && openRow(open)} />
  {:else if !odoc || !owhy}
    <div aria-busy="true" class="flex flex-col gap-2">{#each { length: 10 } as _, i (i)}<Skeleton width="90%" />{/each}</div>
  {:else}
    <h3 class="mb-1 font-semibold">{odoc.headers.subject}</h3>
    <p class="mb-3 text-xs text-ink-2">{who(odoc.headers.from)} · {date(odoc.headers.date)} · {int(odoc.privilege_hit_count)} rule hits</p>
    <WhyPanel why={owhy} />
    <h3 class="u-section-h">Document</h3>
    <div class="max-h-[320px] overflow-auto rounded-sm border border-line p-3"><DocBody text={odoc.body_text} highlights={[]} /></div>
  {/if}
  {#snippet footer()}
    <div class="flex flex-wrap gap-2">
      <Button variant="primary" disabled={!odoc} loading={acting} onclick={() => decide('attorney_client')}>Confirm AC <Kbd>a</Kbd></Button>
      <Button variant="primary" disabled={!odoc} loading={acting} onclick={() => decide('work_product')}>Confirm WP <Kbd>w</Kbd></Button>
      <Button disabled={!odoc} loading={acting} onclick={() => decide(null)}>Not privileged <Kbd>x</Kbd></Button>
    </div>
  {/snippet}
</Drawer>
