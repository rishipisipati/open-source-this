<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, reason } from '../lib/api/client';
  import type { AuditAction, AuditEntry, Job, MatterSummary, ModelCard, Validation } from '../lib/api/types';
  import { matter } from '../lib/stores/matter.svelte';
  import { router, link } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { docLabel } from '../lib/coding';
  import { dateTime, decimal, int, percent } from '../lib/format';
  import Tabs from '../lib/components/Tabs.svelte';
  import Table from '../lib/components/Table.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import Arithmetic, { type Line } from '../lib/components/Arithmetic.svelte';
  import JobProgress from '../lib/components/JobProgress.svelte';

  // Matter: corpus summary, model card, elusion validation (arithmetic shown), demo reviewer, audit log.
  type TabV = 'overview' | 'model' | 'validation' | 'audit';
  const initial = router.query.get('tab');
  let tab = $state<TabV>(initial === 'model' || initial === 'validation' || initial === 'audit' ? initial : 'overview');
  $effect(() => router.setQuery({ tab: tab === 'overview' ? null : tab }));

  let summary = $state<MatterSummary | null>(null);
  let sumErr = $state<string | null>(null);
  let model = $state<ModelCard | null>(null);
  let modelErr = $state<string | null>(null);
  let vals = $state<Validation[] | null>(null);
  let valErr = $state<string | null>(null);
  let current = $state<Validation | null>(null);
  let audit = $state<AuditEntry[] | null>(null);
  let auditCursor = $state<string | null>(null);
  let auditErr = $state<string | null>(null);
  let auditAction = $state('');
  let jobs = $state<{ reindex: number | null; train: number | null; demo: number | null }>({ reindex: null, train: null, demo: null });
  let sample = $state('385');
  let custom = $state('');
  let running = $state(false);
  let demoCount = $state('200');
  let demoErr = $state('5');

  const ld = async <T,>(f: () => Promise<T>, set: (v: T) => void, err: (m: string | null) => void) => {
    err(null);
    try {
      set(await f());
    } catch (e) {
      err(reason(e));
    }
  };
  const loadSummary = () => ld(() => unwrap(api.GET('/api/matter/summary')), (v) => (summary = v), (m) => (sumErr = m));
  const loadModel = () => ld(() => unwrap(api.GET('/api/model')), (v) => (model = v), (m) => (modelErr = m));
  async function loadVals() {
    await ld(() => unwrap(api.GET('/api/validations')), (v) => (vals = v), (m) => (valErr = m));
    if (vals?.[0] && !current) current = vals[0];
  }
  async function loadAudit(more = false) {
    auditErr = null;
    try {
      const query = { limit: 50, ...(auditAction ? { action: auditAction as AuditAction } : {}), ...(more && auditCursor ? { cursor: auditCursor } : {}) };
      const p = await unwrap(api.GET('/api/audit', { params: { query } }));
      audit = more ? [...(audit ?? []), ...p.items.filter((i) => !(audit ?? []).some((a) => a.id === i.id))] : p.items;
      auditCursor = p.next_cursor;
    } catch (e) {
      auditErr = reason(e);
    }
  }
  onMount(() => {
    void loadSummary();
    void loadModel();
    void loadVals();
    void loadAudit();
  });

  async function startJob(kind: 'reindex' | 'train') {
    try {
      const j = kind === 'reindex' ? await unwrap(api.POST('/api/matter/reindex')) : await unwrap(api.POST('/api/model/train'));
      jobs[kind] = j.id;
    } catch (e) {
      toasts.error(`Couldn't start ${kind === 'reindex' ? 'the reindex' : 'training'}. ${reason(e)}`);
    }
  }
  async function runDemo() {
    try {
      const j = await unwrap(api.POST('/api/demo/auto-review', { body: { count: Number(demoCount), error_rate: Number(demoErr) / 100 } }));
      jobs.demo = j.id;
    } catch (e) {
      toasts.error(`Couldn't start the demo reviewer. ${reason(e)}`);
    }
  }
  const sampleSize = $derived(sample === 'custom' ? Number(custom) : Number(sample));
  async function runElusion() {
    if (!(sampleSize >= 30)) return;
    running = true;
    try {
      const v = await unwrap(api.POST('/api/validations', { body: { sample_size: sampleSize, cutoff: 0.5 } }));
      current = v;
      vals = [v, ...(vals ?? []).filter((x) => x.id !== v.id)];
      toasts.success(`Drew ${int(v.sample_size)} documents from ${int(v.null_set_size)} predicted not responsive`);
    } catch (e) {
      toasts.error(`Couldn't run the elusion test. ${reason(e)}`);
    } finally {
      running = false;
    }
  }
  async function refreshValidation(id: number) {
    try {
      current = await unwrap(api.GET('/api/validations/{id}', { params: { path: { id } } }));
    } catch (e) {
      toasts.error(`Couldn't load the elusion test. ${reason(e)}`);
    }
  }
  function jobDone(kind: 'reindex' | 'train' | 'demo') {
    return (j: Job) => {
      jobs[kind] = null;
      if (j.status === 'succeeded') toasts.success(kind === 'reindex' ? 'Rebuilt the search index' : kind === 'train' ? 'Retrained the relevance model' : 'Demo reviewer finished coding');
      if (kind === 'reindex') void loadSummary();
      else void loadModel();
      if (kind === 'demo') void loadAudit();
    };
  }

  const pct = (r: number | undefined, d = 2) => percent(r ?? null, d);
  const elusionLines = $derived.by<Line[]>(() => {
    const v = current;
    if (!v) return [];
    const r = v.result;
    const out: Line[] = [
      { op: '', label: 'Null set (uncoded, score below cutoff)', value: int(v.null_set_size), explanation: `Documents the model predicts not responsive at cutoff ${decimal(v.cutoff, 2)}.` },
      { op: '', label: 'Sample drawn at random', value: int(v.sample_size), explanation: `${int(v.recorded)} of ${int(v.sample_size)} judged so far.` },
      { op: '', label: 'Responsive found in sample', value: int(v.hits), explanation: 'Judged by a reviewer in the validation batch.' },
    ];
    if (r) {
      out.push(
        { op: '=', label: 'Elusion rate', value: `${pct(r.elusion_rate)} (${pct(r.ci_low)}–${pct(r.ci_high)})`, explanation: 'Hits divided by sample, with a Wilson 95% interval.' },
        { op: '±', label: 'Estimated responsive missed', value: `${int(r.est_missed_low)}–${int(r.est_missed_high)}`, explanation: 'Null set times the interval bounds, rounded.' },
        { op: '', label: 'Responsive already found', value: int(v.produced_responsive), explanation: 'Primaries coded responsive when the test started.' },
        { op: '=', label: 'Estimated recall', value: `${pct(r.recall_low, 1)}–${pct(r.recall_high, 1)}`, explanation: 'Found divided by found plus missed, at each bound.' },
      );
    }
    return out;
  });
  const histMax = $derived(Math.max(1, ...(model?.histogram ?? []).map((b) => b.count)));
  const ACTIONS: AuditAction[] = ['code', 'code_family', 'batch_create', 'search_save', 'search_delete', 'train', 'validation_create', 'validation_record', 'validation_complete', 'production_create', 'production_download', 'privlog_create', 'privlog_update', 'privlog_delete', 'reindex', 'ingest', 'auto_review'];
  function detail(d: Record<string, unknown>): string {
    return Object.entries(d)
      .map(([k, v]) => `${k} ${typeof v === 'object' ? JSON.stringify(v) : String(v)}`)
      .join(' · ');
  }
  const custCols = [
    { key: 'name', label: 'Custodian', sortable: true },
    { key: 'email', label: 'Address' },
    { key: 'messages', label: 'Messages', align: 'right' as const, sortable: true },
    { key: 'attachments', label: 'Attachments', align: 'right' as const, sortable: true },
    { key: 'unique_documents', label: 'Unique documents', align: 'right' as const, sortable: true },
  ];
  const auditCols = [
    { key: 'at', label: 'Time' },
    { key: 'user', label: 'Who' },
    { key: 'action', label: 'Action' },
    { key: 'target', label: 'Target' },
    { key: 'detail', label: 'Detail' },
  ];
</script>

<div class="flex min-h-0 flex-1 flex-col gap-3 px-6 py-4">
  <h1 class="text-lg font-semibold">Matter</h1>
  <Tabs label="Matter views" idPrefix="matter" bind:value={tab} tabs={[{ value: 'overview', label: 'Overview' }, { value: 'model', label: 'Model' }, { value: 'validation', label: 'Validation' }, { value: 'audit', label: 'Audit' }]} />
  <div id="matter-panel-{tab}" role="tabpanel" aria-labelledby="matter-tab-{tab}" class="min-h-0 flex-1 overflow-auto">
    {#if tab === 'overview'}
      {#if sumErr}<ErrorState message={sumErr} onretry={loadSummary} />
      {:else if !summary}
        <div aria-busy="true" class="grid grid-cols-6 gap-3">{#each { length: 6 } as _, i (i)}<div class="u-card flex flex-col gap-2 p-4"><Skeleton width="50%" /><Skeleton width="70%" height={18} /></div>{/each}</div>
      {:else}
        <div class="grid grid-cols-6 gap-3">
          {#each [['Messages', int(summary.messages), `${int(summary.inclusive_messages)} inclusive`], ['Attachments', int(summary.attachments), 'text-bearing'], ['Families', int(summary.families), 'message + attachments'], ['Threads', int(summary.threads), `${int(summary.coded)} documents coded`], ['Exact-dup savings', percent(summary.exact_dup_savings_pct / 100, 1), `${int(summary.exact_dup_copies)} copies collapsed`], ['Near-dup groups', int(summary.near_dup_groups), `${int(summary.near_dup_members)} members`]] as [l, v, s] (l)}
            <div class="u-card p-4"><p class="text-xs text-ink-2">{l}</p><p class="num mt-1 font-mono text-xl font-semibold">{v}</p><p class="text-xs text-ink-3">{s}</p></div>
          {/each}
        </div>
        <div class="mt-4 flex items-center gap-4">
          <p class="text-sm text-ink-2">Search index: schema v{summary.index.schema_version}, {int(summary.index.doc_count)} copies, built {summary.index.built_at ? dateTime(summary.index.built_at) : 'never'}{summary.index.stale ? ' · out of date' : ''}. Rebuilt from Postgres at any time.</p>
          <Button onclick={() => startJob('reindex')} disabled={jobs.reindex != null}>Reindex</Button>
        </div>
        {#if jobs.reindex != null}<div class="mt-2 max-w-md"><JobProgress jobId={jobs.reindex} label="Rebuilding search index" ondone={jobDone('reindex')} /></div>{/if}
        <h2 class="mb-2 mt-5 text-sm font-semibold">Custodians</h2>
        <Table caption="Per-custodian counts" columns={custCols} rows={summary.custodians} key={(c) => c.id} empty="No custodians loaded.">
          {#snippet row(c)}
            <td>{c.name}</td><td class="font-mono text-xs text-ink-2">{c.email}</td>
            <td class="r num font-mono">{int(c.messages)}</td><td class="r num font-mono">{int(c.attachments)}</td><td class="r num font-mono">{int(c.unique_documents)}</td>
          {/snippet}
        </Table>
      {/if}
    {:else if tab === 'model'}
      {#if modelErr}<ErrorState message={modelErr} onretry={loadModel} />
      {:else if !model}<div aria-busy="true"><SkeletonRows rows={6} cols={3} /></div>
      {:else}
        <div class="grid grid-cols-[320px_1fr] gap-4">
          <div class="u-card flex flex-col gap-2 p-4 text-sm">
            <h2 class="font-semibold">Relevance model</h2>
            {#if model.status === 'untrained' || !model.run}
              <p class="text-ink-2">The model trains after {int(model.min_codes)} codes ({int(model.codes_total)} so far).</p>
            {:else}
              <dl class="grid grid-cols-[1fr_auto] gap-y-1">
                <dt class="text-ink-2">Trained on</dt><dd class="num font-mono">{int(model.run.trained_on)} codes</dd>
                <dt class="text-ink-2">Responsive / not</dt><dd class="num font-mono">{int(model.run.positives)} / {int(model.run.negatives)}</dd>
                <dt class="text-ink-2">Last trained</dt><dd class="num font-mono text-xs">{dateTime(model.run.created_at)}</dd>
                <dt class="text-ink-2">Version</dt><dd class="num font-mono">run {model.run.id}</dd>
                <dt class="text-ink-2">New codes since</dt><dd class="num font-mono">{int(model.codes_since_train)}</dd>
              </dl>
            {/if}
            <Button onclick={() => startJob('train')} disabled={jobs.train != null || model.codes_total < model.min_codes}>Retrain now</Button>
            {#if jobs.train != null}<JobProgress jobId={jobs.train} label="Training" unit="steps" ondone={jobDone('train')} />{/if}
            <p class="text-xs text-ink-3">Scores order the queue. They never code a document.</p>
          </div>
          <div class="flex flex-col gap-4">
            <figure class="u-card p-4">
              <figcaption class="mb-2 text-sm font-semibold">Score histogram (uncoded documents)</figcaption>
              <div class="flex h-32 items-end gap-0.5" role="img" aria-label="Score histogram: {model.histogram.map((b) => `${decimal(b.lo, 2)} to ${decimal(b.hi, 2)}: ${b.count}`).join('; ')}">
                {#each model.histogram as b, i (i)}<span class="flex-1 bg-chart-1" style="height: {Math.max(1, (b.count / histMax) * 100)}%" title="{decimal(b.lo, 2)}–{decimal(b.hi, 2)}: {b.count}"></span>{/each}
              </div>
              <p class="mt-1 flex justify-between font-mono text-2xs text-ink-3"><span>0.00</span><span>0.50</span><span>1.00</span></p>
            </figure>
            <div class="grid grid-cols-2 gap-4">
              {#each [['Top responsive terms', model.top_positive], ['Top not-responsive terms', model.top_negative]] as const as [title, terms] (title)}
                <section class="u-card p-4">
                  <h3 class="mb-2 text-sm font-semibold">{title}</h3>
                  {#if terms.length === 0}<p class="text-xs text-ink-3">Appears after training.</p>{/if}
                  <ul class="flex flex-col gap-0.5 text-sm">
                    {#each terms as t (t.term)}<li class="flex justify-between"><span>{t.term}</span><span class="num font-mono text-xs">{t.weight >= 0 ? '+' : '−'}{decimal(Math.abs(t.weight), 2)}</span></li>{/each}
                  </ul>
                </section>
              {/each}
            </div>
          </div>
        </div>
      {/if}
    {:else if tab === 'validation'}
      <div class="grid grid-cols-[340px_1fr] gap-4">
        <div class="flex flex-col gap-4">
          <section class="u-card flex flex-col gap-3 p-4" aria-labelledby="el-h">
            <h2 id="el-h" class="text-sm font-semibold">Elusion test</h2>
            <p class="text-xs text-ink-2">Samples the uncoded documents the model predicts not responsive. A reviewer judges the sample; the result estimates recall.</p>
            <Segmented label="Sample size" bind:value={sample} options={[{ value: '385', label: '385' }, { value: '600', label: '600' }, { value: '1000', label: '1,000' }, { value: 'custom', label: 'Custom' }]} />
            {#if sample === 'custom'}<Input label="Custom sample size" bind:value={custom} numeric inputmode="numeric" error={custom && !(Number(custom) >= 30) ? 'At least 30' : null} />{/if}
            <Button variant="primary" loading={running} disabled={!(sampleSize >= 30)} onclick={runElusion}>Run elusion test</Button>
          </section>
          {#if matter.value && matter.generated}
            <section class="u-card flex flex-col gap-3 p-4" aria-labelledby="demo-h">
              <h2 id="demo-h" class="text-sm font-semibold">Demo reviewer</h2>
              <p class="text-xs text-ink-2">Codes the next queue documents from the generated corpus's known labels, with deliberate mistakes, so you can watch the model learn. Its codes are logged as demo-reviewer.</p>
              <div class="grid grid-cols-2 gap-3">
                <Input label="Documents" bind:value={demoCount} numeric inputmode="numeric" />
                <Input label="Error rate" unit="%" bind:value={demoErr} numeric inputmode="numeric" />
              </div>
              <Button onclick={runDemo} disabled={jobs.demo != null || !(Number(demoCount) > 0)}>Run demo reviewer</Button>
              {#if jobs.demo != null}<JobProgress jobId={jobs.demo} label="Demo reviewer coding" ondone={jobDone('demo')} />{/if}
            </section>
          {:else if matter.value}
            <p class="text-xs text-ink-3">Demo reviewer and actual recall exist only for the generated corpus.</p>
          {/if}
        </div>
        <div class="flex flex-col gap-3">
          {#if valErr}<ErrorState message={valErr} onretry={loadVals} />
          {:else if !vals}<div aria-busy="true" class="u-card flex flex-col gap-2 p-4">{#each { length: 6 } as _, i (i)}<Skeleton />{/each}</div>
          {:else if !current}<EmptyState message="No elusion test yet. Pick a sample size and run one." />
          {:else}
            <div class="flex items-center gap-3 text-sm">
              {#if vals.length > 1}
                <div class="w-56"><Select label="Elusion test" hideLabel value={String(current.id)} onchange={(e) => refreshValidation(Number(e.currentTarget.value))} options={vals.map((v) => ({ value: String(v.id), label: `Test ${v.id} · ${dateTime(v.created_at)}` }))} /></div>
              {/if}
              <span class="text-ink-2">{current.status === 'complete' ? `Complete ${dateTime(current.completed_at)}` : `Sampling: ${int(current.recorded)} of ${int(current.sample_size)} judged`}</span>
              {#if current.batch_id != null}<a class="text-accent underline" href="/review?batch={current.batch_id}" onclick={link}>Review {int(current.sample_size)} sampled docs</a>{/if}
              <Button size="sm" variant="ghost" onclick={() => current && refreshValidation(current.id)}>Refresh</Button>
            </div>
            <div class="grid grid-cols-[1fr_220px] items-start gap-4">
              <Arithmetic title="Elusion test result" lines={elusionLines} formula={current.result?.formula} />
              {#if current.actual_recall}
                <div class="u-card border-dashed p-4 text-sm">
                  <p class="text-ink-2">Actual recall</p>
                  <p class="num font-mono text-xl font-semibold">{percent(current.actual_recall.value, 1)}</p>
                  <p class="text-xs text-ink-3">{current.actual_recall.label}: computed from the generator's known labels, never shown during review.</p>
                </div>
              {/if}
            </div>
            <p class="text-xs text-ink-3">The stop decision belongs to the reviewing lawyers. This card shows the arithmetic behind it.</p>
          {/if}
        </div>
      </div>
    {:else}
      <div class="mb-3 flex items-end gap-3">
        <div class="w-56"><Select label="Action" bind:value={auditAction} onchange={() => loadAudit()} options={[{ value: '', label: 'All actions' }, ...ACTIONS.map((a) => ({ value: a, label: a.replace(/_/g, ' ') }))]} /></div>
      </div>
      {#if auditErr}<ErrorState message={auditErr} onretry={() => loadAudit()} />
      {:else}
        <div aria-busy={!audit}>
          <Table caption="Audit log" columns={auditCols} rows={audit ?? []} key={(a) => a.id} loading={!audit} empty="No audit entries match.">
            {#snippet row(a)}
              <td class="num whitespace-nowrap font-mono text-xs">{dateTime(a.at)}</td>
              <td>{a.actor === 'demo-reviewer' ? 'demo-reviewer' : a.actor === 'system' ? 'system' : (a.user?.name ?? 'unknown')}</td>
              <td>{a.action.replace(/_/g, ' ')}</td>
              <td class="num font-mono text-xs">{a.target_kind === 'document' && a.target_id != null ? docLabel(a.target_id) : a.target_kind ? `${a.target_kind} ${a.target_id ?? ''}` : ''}</td>
              <td class="max-w-[420px] truncate font-mono text-xs text-ink-2">{detail(a.detail)}</td>
            {/snippet}
          </Table>
        </div>
        {#if auditCursor}<Button class="mt-3" onclick={() => loadAudit(true)}>Load more</Button>{/if}
      {/if}
    {/if}
  </div>
  <p class="text-center text-xs text-ink-3">Winnow suggests. Reviewing lawyers decide.</p>
</div>
