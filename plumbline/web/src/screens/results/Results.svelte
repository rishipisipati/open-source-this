<script lang="ts">
  import { untrack } from 'svelte';
  import { api, toApiError, unwrap, type FlagCode, type FormResults, type FormSummary, type ResultItem, type SittingSummary } from '../../lib/api/client';
  import { navigate, router } from '../../lib/router.svelte';
  import { session, domainDot, domainName } from '../../lib/session.svelte';
  import { explain } from '../../lib/explain.svelte';
  import { dateTime, f2, pct } from '../../lib/format';
  import { pageKey } from '../../lib/ui.svelte';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import ItemStatus from '../../lib/components/ItemStatus.svelte';
  import Select from '../../lib/components/Select.svelte';
  import Skeleton from '../../lib/components/Skeleton.svelte';
  import StatTile from '../../lib/components/StatTile.svelte';
  import StatusChip from '../../lib/components/StatusChip.svelte';
  import Table, { type Column } from '../../lib/components/Table.svelte';
  import ResultItemDrawer from './ResultItemDrawer.svelte';
  import ScoreHistogram from './ScoreHistogram.svelte';
  import { FLAGS } from './flags';

  let { formId }: { formId: number | null } = $props();

  let forms = $state<FormSummary[]>([]);
  let formsState = $state<'loading' | 'error' | 'ready'>('loading');
  let sittings = $state<SittingSummary[]>([]);
  let res = $state<FormResults | null>(null);
  let resState = $state<'idle' | 'loading' | 'error' | 'notpublished' | 'ready'>('idle');
  let selected = $state(-1);
  let table = $state<ReturnType<typeof Table<ResultItem>> | null>(null);
  let drawerOpen = $state(false);
  let drawerItem = $state<number | null>(null);
  let sort = $state('position');
  let flagFilter = $state<string>('');

  const sittingId = $derived(router.query.get('sitting') ? Number(router.query.get('sitting')) : null);
  const form = $derived(forms.find((f) => f.id === formId));

  async function loadForms() {
    formsState = 'loading';
    try {
      const [f, up, past] = await Promise.all([
        unwrap(api.GET('/api/forms', { params: { query: { status: 'published' } } })),
        unwrap(api.GET('/api/sittings', { params: { query: { when: 'upcoming' } } })).catch(() => [] as SittingSummary[]),
        unwrap(api.GET('/api/sittings', { params: { query: { when: 'past' } } })).catch(() => [] as SittingSummary[]),
        session.loadBlueprint().catch(() => null),
      ]);
      forms = f;
      const seen = new Set<number>();
      sittings = [...past, ...up].filter((s) => (seen.has(s.id) ? false : (seen.add(s.id), true)));
      formsState = 'ready';
      if (formId === null && f.length) {
        const pick = f.find((x) => x.attempt_count > 0) ?? f[0];
        navigate(`/results/${pick.id}`, { replace: true });
      }
    } catch {
      formsState = 'error';
    }
  }
  $effect(() => {
    untrack(() => void loadForms());
  });

  let seq = 0;
  async function loadResults() {
    if (formId === null) return;
    const my = ++seq;
    resState = 'loading';
    try {
      const r = await unwrap(api.GET('/api/forms/{formId}/results', { params: { path: { formId }, query: { sitting_id: sittingId ?? undefined } } }));
      if (my !== seq) return;
      res = r;
      resState = 'ready';
    } catch (e) {
      if (my !== seq) return;
      resState = toApiError(e).code === 'form-not-published' ? 'notpublished' : 'error';
    }
  }
  $effect(() => {
    void [formId, sittingId];
    untrack(() => void loadResults());
  });

  const noAttempts = $derived(res !== null && (res.kpis.n.value ?? 0) === 0);
  const rows = $derived.by(() => {
    if (!res) return [];
    let r = res.items;
    if (flagFilter === 'any') r = r.filter((i) => i.flags.length > 0);
    else if (flagFilter) r = r.filter((i) => i.flags.includes(flagFilter as FlagCode));
    const desc = sort.startsWith('-');
    const k = desc ? sort.slice(1) : sort;
    const val = (i: ResultItem): number | string => (k === 'code' ? i.code : k === 'p' ? (i.p ?? -1) : k === 'r_pb' ? (i.r_pb ?? -2) : k === 'flags' ? i.flags.length : i.position);
    return [...r].sort((a, b) => {
      const va = val(a);
      const vb = val(b);
      const c = va < vb ? -1 : va > vb ? 1 : a.position - b.position;
      return desc ? -c : c;
    });
  });
  const flaggedCount = $derived(res?.items.filter((i) => i.flags.length).length ?? 0);

  function open(r: ResultItem) {
    drawerItem = r.item_id;
    drawerOpen = true;
  }
  async function explainFlag(r: ResultItem, code: FlagCode) {
    if (!formId) return;
    const fid = formId;
    explain.load(async () => {
      const d = await unwrap(
        api.GET('/api/forms/{formId}/results/items/{itemId}', { params: { path: { formId: fid, itemId: r.item_id }, query: { sitting_id: sittingId ?? undefined } } }),
      );
      const f = d.flags.find((x) => x.code === code);
      if (!f) throw new Error('flag missing');
      return f.trace;
    });
  }

  function onKey(e: KeyboardEvent) {
    if (!pageKey(e) || resState !== 'ready') return;
    if (e.key === 'j') {
      e.preventDefault();
      table?.move(1);
    } else if (e.key === 'k') {
      e.preventDefault();
      table?.move(-1);
    }
  }
  function onsort(k: string) {
    sort = sort === k ? '-' + k : k;
  }

  const columns: Column[] = [
    { key: 'position', label: '#', align: 'right', sortable: true, width: '56px' },
    { key: 'code', label: 'ID', sortable: true, width: '100px' },
    { key: 'domain', label: 'Domain', width: '210px' },
    { key: 'status', label: 'Status', width: '120px' },
    { key: 'p', label: 'p', align: 'right', sortable: true, width: '72px' },
    { key: 'r_pb', label: 'r_pb', align: 'right', sortable: true, width: '80px' },
    { key: 'flags', label: 'Flags', sortable: true },
    { key: 'dist', label: 'Options A–D', width: '220px' },
  ];
  const flagOptions = [{ value: 'any', label: 'Any flag' }, ...Object.entries(FLAGS).map(([k, v]) => ({ value: k, label: v.label }))];
  const formSittings = $derived(sittings.filter((s) => s.form_id === formId));
</script>

<svelte:window onkeydown={onKey} />

{#if formsState === 'loading'}
  <div class="flex flex-col gap-4 p-6" aria-busy="true" aria-label="Loading results">
    <Skeleton w="260px" h={28} />
    <div class="grid grid-cols-6 gap-3">{#each [0, 1, 2, 3, 4, 5] as i (i)}<Skeleton h={88} />{/each}</div>
    <Skeleton h={200} />
  </div>
{:else if formsState === 'error'}
  <EmptyState tone="error" title="Could not load results" body="The analysis service returned an error. Retry.">
    {#snippet action()}<Button onclick={loadForms}>Retry</Button>{/snippet}
  </EmptyState>
{:else if forms.length === 0}
  <EmptyState title="No results yet" body="Publish a form and run a sitting to see score distributions and item analysis.">
    {#snippet action()}<Button variant="primary" onclick={() => navigate('/forms')}>Go to Forms</Button>{/snippet}
  </EmptyState>
{:else}
  <div class="h-full overflow-y-auto">
    <div class="flex flex-col gap-5 p-6">
      <header class="flex flex-wrap items-center gap-3">
        <h1 class="mr-2 font-display text-2xl font-semibold text-fg">Results</h1>
        <Select
          label="Form"
          hideLabel
          class="w-64"
          options={[
            ...forms.map((f) => ({ value: f.id, label: `${f.name} · ${f.attempt_count} attempts` })),
            ...(formId !== null && !form && res ? [{ value: formId, label: res.form_name }] : []),
          ]}
          value={formId ?? ''}
          onchange={(e) => navigate(`/results/${(e.currentTarget as HTMLSelectElement).value}`)}
        />
        <Select
          label="Sitting"
          hideLabel
          class="w-64"
          options={formSittings.map((s) => ({ value: s.id, label: s.name }))}
          placeholder="All sittings"
          value={sittingId ?? ''}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLSelectElement).value;
            navigate(`/results/${formId}${v === '' ? '' : `?sitting=${v}`}`, { replace: true });
          }}
        />
        {#if res}<p class="ml-auto text-xs text-fg-muted">Cut {res.cut_score} / {res.length} · computed {dateTime(res.computed_at)}</p>{/if}
      </header>

      {#if resState === 'loading' && !res}
        <div class="grid grid-cols-6 gap-3" aria-busy="true" aria-label="Loading results">{#each [0, 1, 2, 3, 4, 5] as i (i)}<Skeleton h={88} />{/each}</div>
        <Skeleton h={200} />
      {:else if resState === 'error'}
        <EmptyState tone="error" title="Could not load results" body="The analysis service returned an error. Retry.">
          {#snippet action()}<Button onclick={loadResults}>Retry</Button>{/snippet}
        </EmptyState>
      {:else if resState === 'notpublished'}
        <EmptyState title="This form is not published" body="Results exist only for published forms. Publish it from the form builder first.">
          {#snippet action()}<Button onclick={() => navigate(`/forms/${formId}`)}>Open in builder</Button>{/snippet}
        </EmptyState>
      {:else if res && noAttempts}
        <EmptyState title="No submitted attempts" body="Results appear once candidates submit. In a demo, simulate candidates from the sitting.">
          {#snippet action()}<Button variant="primary" onclick={() => navigate('/sittings')}>Go to Sittings</Button>{/snippet}
        </EmptyState>
      {:else if res}
        <section aria-label="Key statistics" class="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-6 {resState === 'loading' ? 'opacity-60' : ''}" data-testid="kpis">
          <StatTile label="Candidates" stat={res.kpis.n} sub={form?.name} />
          <StatTile label="Mean" stat={res.kpis.mean} sub="of {res.length}" />
          <StatTile label="SD" stat={res.kpis.sd} sub="score points" />
          <StatTile label="KR-20" stat={res.kpis.kr20} sub="reliability" />
          <StatTile label="SEM" stat={res.kpis.sem} sub="score points" />
          <StatTile label="Pass rate" stat={res.kpis.pass_rate} sub="at cut {res.cut_score}" />
        </section>

        <section aria-labelledby="dist-h" class="rounded-md border border-border bg-surface p-4">
          <h2 id="dist-h" class="caps mb-3">Score distribution</h2>
          <ScoreHistogram histogram={res.histogram} cut={res.cut_score} length={res.length} />
        </section>

        <section aria-labelledby="ia-h" class="overflow-hidden rounded-md border border-border bg-surface">
          <div class="flex flex-wrap items-center gap-3 border-b border-border px-4 py-2.5">
            <h2 id="ia-h" class="text-sm font-semibold text-fg">Item analysis</h2>
            <span class="text-xs text-fg-muted">{res.items.length} item{res.items.length === 1 ? "" : "s"} · {flaggedCount} flagged · <kbd class="font-mono">j</kbd>/<kbd class="font-mono">k</kbd> move, Enter opens</span>
            <Select label="Filter by flag" hideLabel class="ml-auto w-48" options={flagOptions} placeholder="All items" bind:value={flagFilter} />
          </div>
          <Table bind:this={table} label="Item analysis" testid="item-analysis" {rows} {columns} rowKey={(r) => r.item_id} bind:selected {sort} {onsort} onopen={open} rowcount={rows.length}>
            {#snippet cell(r, c)}
              {#if c.key === 'position'}<span class="num text-fg-muted">{r.position}</span>
              {:else if c.key === 'code'}<span class="num font-medium text-fg">{r.code}</span>
              {:else if c.key === 'domain'}<span class="flex items-center gap-2 text-fg-muted"
                  ><span class="size-2 rounded-xs {domainDot(session.domain(r.domain_id)?.position)}"></span><span class="truncate">{domainName(r.domain_id)}</span></span
                >
              {:else if c.key === 'status'}<ItemStatus status={r.status} />
              {:else if c.key === 'p'}<span class="num {r.p !== null && (r.p < 0.3 || r.p > 0.95) ? 'font-semibold text-warning-fg' : 'text-fg'}">{f2(r.p)}</span>
              {:else if c.key === 'r_pb'}<span class="num {r.r_pb !== null && r.r_pb < 0.1 ? 'font-semibold text-danger-fg' : 'text-fg'}">{f2(r.r_pb)}</span>
              {:else if c.key === 'flags'}<span class="flex flex-wrap gap-1">
                  {#each r.flags as f (f)}
                    <StatusChip tone={FLAGS[f]?.tone ?? 'warning'} icon="flag" label="{FLAGS[f]?.label}: {FLAGS[f]?.rule}. Explain" onclick={(e) => (e.stopPropagation(), explainFlag(r, f))}>{FLAGS[f]?.label ?? f}</StatusChip>
                  {/each}
                </span>
              {:else if c.key === 'dist'}
                <span class="flex h-3 w-full overflow-hidden rounded-xs bg-surface-3" role="img" aria-label="Option shares: {r.option_shares.map((o) => `${o.label} ${pct(o.share)}`).join(', ')}">
                  {#each r.option_shares as o, i (o.label)}
                    <span class="h-full {['bg-chart-1', 'bg-chart-2', 'bg-chart-3', 'bg-chart-4'][i % 4]} border-r border-surface last:border-r-0" style="width: {o.share * 100}%" title="{o.label} {pct(o.share)}"></span>
                  {/each}
                </span>
              {/if}
            {/snippet}
            {#snippet empty()}<EmptyState compact title="No items match this flag" body="Choose another flag or show all items.">
                {#snippet action()}<Button onclick={() => (flagFilter = '')}>Show all items</Button>{/snippet}
              </EmptyState>{/snippet}
          </Table>
        </section>
      {/if}
    </div>
  </div>
{/if}

{#if formId !== null}
  <ResultItemDrawer bind:open={drawerOpen} {formId} formName={res?.form_name ?? form?.name ?? 'this form'} itemId={drawerItem} {sittingId} onsent={loadResults} />
{/if}
