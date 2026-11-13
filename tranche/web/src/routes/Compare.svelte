<script lang="ts">
  /**
   * Scenario compare (flows F11): columns = saved scenarios (first = baseline) and an optional
   * "Current cap table" column. Uses each scenario's saved, server-computed result.
   */
  import Download from '@lucide/svelte/icons/download';
  import X from '@lucide/svelte/icons/x';
  import Star from '@lucide/svelte/icons/star';
  import Columns2 from '@lucide/svelte/icons/columns-2';
  import Button from '../lib/components/Button.svelte';
  import IconButton from '../lib/components/IconButton.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import Switch from '../lib/components/Switch.svelte';
  import Swatch from '../lib/components/Swatch.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Num from '../lib/components/Num.svelte';
  import { resource } from '../lib/stores/resource.svelte';
  import { getCap, getScenarios, keys } from '../lib/data';
  import { api, unwrap, ApiError, downloadText, toCsv, type Schemas } from '../lib/api/client';
  import { session, seriesKey } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts } from '../lib/stores/ui.svelte';
  import { commands } from '../lib/stores/commands.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { grid } from '../lib/grid';
  import { GROUP_LABEL, paletteIndex } from '../lib/model';
  import { Rational } from '../lib/engine/rational';
  import { fmtMoney, fmtPct, fmtPrice, fmtPts, fmtShares, fmtDate, todayISO, deltaTone, slugify } from '../lib/format';

  type Scenario = Schemas['Scenario'];
  const cid = $derived(router.route.params.cid as string);
  const ids = $derived((router.query.get('ids') ?? '').split(',').filter(Boolean).slice(0, 3));
  const showCurrent = $derived(router.query.get('current') === '1');
  const today = todayISO();

  const list = resource(() => keys.scenarios(cid), () => getScenarios(cid));
  const cap = resource(() => keys.cap(cid, today), () => getCap(cid));
  const loaded = resource(
    () => (ids.length ? `compare:${cid}:${ids.join(',')}` : null),
    async () =>
      Promise.all(
        ids.map(async (id) => {
          try {
            return { id, s: await unwrap(api.GET('/companies/{companyId}/scenarios/{scenarioId}', { params: { path: { companyId: cid, scenarioId: id } } })), missing: false };
          } catch (e) {
            if (e instanceof ApiError && e.status === 404) return { id, s: null, missing: true };
            throw e;
          }
        }),
      ),
  );

  interface Col {
    id: string;
    name: string;
    s: Scenario | null;
    current?: boolean;
    missing?: boolean;
  }
  const cols = $derived.by((): Col[] => {
    const out: Col[] = (loaded.data ?? []).map((x) => ({ id: x.id, name: x.s?.name ?? 'Scenario not found', s: x.s, missing: x.missing }));
    if (showCurrent) out.push({ id: 'current', name: `Current cap table`, s: null, current: true });
    return out;
  });
  const baseline = $derived(cols.find((c) => c.s?.result) ?? null);
  const valid = $derived((loaded.data ?? []).filter((x) => x.s).length);

  function setIds(next: string[]) {
    router.setQuery({ ids: next.join(',') || null });
  }
  function makeBaseline(id: string) {
    setIds([id, ...ids.filter((x) => x !== id)]);
  }

  // Rows
  interface Row {
    key: string;
    label: string;
    kind: 'money' | 'price' | 'shares' | 'text';
    get: (c: Col) => string | null;
  }
  const cur = $derived(cap.data);
  const inputRows: Row[] = [
    { key: 'pre', label: 'Pre-money', kind: 'money', get: (c) => c.s?.inputs.preMoney ?? null },
    { key: 'raise', label: 'Raise', kind: 'money', get: (c) => c.s?.raise ?? null },
    { key: 'poolMode', label: 'Pool mode', kind: 'text', get: (c) => (c.s ? (c.s.inputs.pool.mode === 'pre' ? 'Pre-money (shuffle)' : c.s.inputs.pool.mode === 'post' ? 'Post-money' : 'None') : null) },
    {
      key: 'poolTarget',
      label: 'Pool target',
      kind: 'text',
      get: (c) => (c.s ? (c.s.inputs.pool.mode === 'none' ? '—' : c.s.inputs.pool.sizing === 'exact' ? `${fmtShares(c.s.inputs.pool.exactShares ?? 0)} sh` : fmtPct(c.s.inputs.pool.targetAvailable, 2)) : null),
    },
    { key: 'safes', label: 'SAFEs converting', kind: 'text', get: (c) => (c.s ? String(c.s.inputs.safes.filter((x) => x.include).length) : null) },
  ];
  const outputRows: Row[] = [
    { key: 'pps', label: 'Price per share', kind: 'price', get: (c) => (c.current ? (cur?.lastPricedRound?.pricePerShare ?? null) : (c.s?.result?.pricePerShare ?? null)) },
    { key: 'post', label: 'Post-money', kind: 'money', get: (c) => c.s?.result?.postMoney ?? null },
    { key: 'fd', label: 'FD shares after', kind: 'shares', get: (c) => (c.current ? (cur ? String(cur.totals.fullyDilutedShares) : null) : c.s?.result ? String(c.s.result.fdPost) : null) },
    {
      key: 'pref',
      label: 'New class preference',
      kind: 'money',
      get: (c) => {
        const r = c.s?.result;
        if (!r || !c.s) return null;
        const sh = r.investors.reduce((a, i) => a + i.shares, 0) + r.safes.reduce((a, s) => a + s.shares, 0);
        return Rational.from(r.pricePerShare).mul(sh).mul(Rational.from(c.s.inputs.newClass.liquidationMultiple)).toFixed(2);
      },
    },
  ];
  function fmt(kind: Row['kind'], v: string | null): string {
    if (v === null) return '—';
    if (kind === 'money') return fmtMoney(v, { dp: 0 });
    if (kind === 'price') return fmtPrice(v);
    if (kind === 'shares') return fmtShares(v);
    return v;
  }
  function differs(row: Row, c: Col): string | null {
    if (!baseline || c.id === baseline.id) return null;
    const a = row.get(baseline);
    const b = row.get(c);
    if (a === null || b === null || a === b) return null;
    if (row.kind === 'text') return b !== a ? 'differs from baseline' : null;
    const d = Rational.from(b).sub(Rational.from(a));
    if (d.isZero()) return null;
    return `differs from baseline by ${d.gt(0) ? '+' : '−'}${fmt(row.kind, d.abs().toFixed(row.kind === 'price' ? 6 : row.kind === 'shares' ? 0 : 2))}`;
  }

  // Per-stakeholder FD % after.
  const holders = $derived.by(() => {
    const m = new Map<string, { key: string; label: string; group: string; stakeholderId: string | null }>();
    for (const c of cols) for (const r of c.s?.result?.rows ?? []) if (!m.has(r.key)) m.set(r.key, { key: r.key, label: r.group === 'pool_available' ? 'Option pool (available)' : r.label, group: r.group, stakeholderId: r.stakeholderId ?? null });
    if (showCurrent) for (const s of cur?.stakeholders ?? []) if (!m.has(s.stakeholderId)) m.set(s.stakeholderId, { key: s.stakeholderId, label: s.name, group: s.group, stakeholderId: s.stakeholderId });
    const order = ['founders', 'employees_advisors', 'investors', 'other', 'pool_available'];
    const base = cols.find((c) => c.s?.result) ?? null;
    const after = (key: string) => {
      const r = base?.s?.result?.rows.find((x) => x.key === key);
      return r ? Rational.from(r.fdPctAfter) : Rational.ZERO;
    };
    return [...m.values()].sort((a, b) => order.indexOf(a.group) - order.indexOf(b.group) || after(b.key).cmp(after(a.key)) || a.label.localeCompare(b.label));
  });
  function pctAfter(c: Col, key: string): string | null {
    if (c.current) {
      if (!cur) return null;
      if (key.startsWith('pool:')) return cur.groups.find((g) => g.group === 'pool_available')?.fdPct ?? null;
      return cur.stakeholders.find((s) => s.stakeholderId === key)?.fdPct ?? '0';
    }
    const r = c.s?.result;
    if (!r) return null;
    return r.rows.find((x) => x.key === key)?.fdPctAfter ?? '0';
  }
  const groupsInOrder = $derived([...new Set(holders.map((h) => h.group))]);

  function exportCsv() {
    const head = ['Metric', ...cols.map((c) => c.name)];
    const rows: (string | null)[][] = [
      ...[...inputRows, ...outputRows].map((r) => [r.label, ...cols.map((c) => r.get(c))]),
      ...holders.map((h) => [`${h.label} FD % after`, ...cols.map((c) => pctAfter(c, h.key))]),
    ];
    downloadText(`${slugify(session.company?.name ?? 'company')}_scenario_compare_${today}.csv`, toCsv([head, ...rows]));
    toasts.success('Exported comparison.');
  }

  $effect(() => page.set({ crumbs: [{ label: session.company?.name ?? '' }, { label: 'Round modeler', href: cpath(cid, '/rounds') }, { label: 'Compare' }], title: 'Compare scenarios' }));
  $effect(() =>
    commands.registerPage([
      { id: 'compare:export', label: 'Export comparison CSV', group: 'This page', run: exportCsv },
      { id: 'compare:current', label: showCurrent ? 'Hide current cap table column' : 'Show current cap table column', group: 'This page', run: () => router.setQuery({ current: showCurrent ? null : '1' }) },
    ]),
  );
  let picked = $state<string[]>([]);
  const palette = $derived(session.palette);
</script>

<div class="mx-auto max-w-[1360px] space-y-3 px-6 py-5">
  <PageHeader title="Compare scenarios" overline="Round modeler">
    {#snippet sub()}First column is the baseline; differences are marked against it. Saved results only — unsaved edits aren’t included.{/snippet}
    {#snippet actions()}
      <Switch id="show-current" label="Current cap table column" checked={showCurrent} onchange={(v) => router.setQuery({ current: v ? '1' : null })} />
      <Button icon={Download} onclick={exportCsv} disabledReason={valid < 2 ? 'Pick at least two scenarios first.' : null}>Export comparison CSV</Button>
    {/snippet}
  </PageHeader>

  {#if loaded.error}
    <ErrorCard what="the comparison" error={loaded.error} onretry={loaded.reload} overviewHref={cpath(cid)} />
  {:else if ids.length < 2 || (loaded.data && valid < 2 && !loaded.loading)}
    <div class="panel p-6">
      <EmptyState compact icon={Columns2} title="Pick at least two scenarios to compare." body="Choose two or three saved scenarios.">
        {#snippet actions()}
          <fieldset class="w-full max-w-md text-left">
            <legend class="vh">Scenarios</legend>
            {#if list.loading}<Skeleton h="14px" />{/if}
            <ul class="space-y-1.5">
              {#each list.data ?? [] as s (s.id)}
                <li>
                  <label class="flex items-center gap-2 text-sm">
                    <input type="checkbox" class="size-3.5 accent-[var(--color-accent)]" checked={picked.includes(s.id)} onchange={() => (picked = picked.includes(s.id) ? picked.filter((x) => x !== s.id) : [...picked, s.id].slice(-3))} />
                    <span class="font-semibold">{s.name}</span><span class="text-xs text-text-muted">{fmtMoney(s.preMoney, { dp: 0 })} pre</span>
                  </label>
                </li>
              {/each}
            </ul>
            <Button variant="primary" class="mt-3" disabledReason={picked.length < 2 ? 'Select 2 or 3 scenarios to compare.' : null} onclick={() => setIds(picked)}>Compare</Button>
          </fieldset>
        {/snippet}
      </EmptyState>
    </div>
  {:else}
    <section class="panel overflow-x-auto" aria-busy={loaded.loading}>
      <table class="tbl cmp" role="grid" aria-label="Scenario comparison" use:grid={{}}>
        <thead>
          <tr>
            <th scope="col" class="w-[15rem]">Metric</th>
            {#each cols as c, i (c.id)}
              <th scope="col" class="r col-h">
                <span class="flex items-center justify-end gap-1">
                  {#if i === 0 && !c.current && !c.missing}<span class="tag tag-trace">Baseline</span>{/if}
                  {#if c.current}<span>Current cap table</span>
                  {:else if c.missing}<span class="text-danger">Scenario not found</span>
                  {:else}<a href={cpath(cid, `/rounds/${c.id}`)} class="normal-case no-underline hover:underline">{c.name}</a>{/if}
                  {#if !c.current && i > 0 && !c.missing}<IconButton size="sm" label="Set {c.name} as baseline" icon={Star} onclick={() => makeBaseline(c.id)} />{/if}
                  {#if !c.current}<IconButton size="sm" label="Remove {c.missing ? 'missing scenario' : c.name} column" icon={X} onclick={() => setIds(ids.filter((x) => x !== c.id))} />{/if}
                </span>
                {#if c.current}<span class="grp">as of {fmtDate(today)}</span>{/if}
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#if loaded.loading}
            {#each [0, 1, 2, 3, 4, 5] as i (i)}<tr><td><Skeleton w="60%" /></td>{#each ids as id (id)}<td><Skeleton w="50%" class="ml-auto" /></td>{/each}</tr>{/each}
          {:else}
            <tr class="group-row"><td colspan={cols.length + 1}>Inputs</td></tr>
            {#each inputRows as row (row.key)}
              <tr data-row tabindex="-1">
                <th scope="row" class="font-medium">{row.label}</th>
                {#each cols as c (c.id)}
                  {@const d = differs(row, c)}
                  <td class="r {row.kind === 'text' ? 'txt' : ''} {d ? 'diff' : ''}" aria-label={d ? `${fmt(row.kind, row.get(c))}, ${d}` : undefined}>{c.current ? '—' : fmt(row.kind, row.get(c))}</td>
                {/each}
              </tr>
            {/each}
            <tr class="group-row"><td colspan={cols.length + 1}>Outputs</td></tr>
            {#each outputRows as row (row.key)}
              <tr data-row tabindex="-1">
                <th scope="row" class="font-medium">{row.label}</th>
                {#each cols as c (c.id)}
                  {@const d = differs(row, c)}
                  {@const v = row.get(c)}
                  <td class="r {d ? 'diff' : ''}" aria-label={d ? `${fmt(row.kind, v)}, ${d}` : undefined}>
                    {#if row.key === 'pps' && c.s?.result && !c.current}
                      <Num value={fmtPrice(v)} id="scenario:{c.id}:pps" context="price per share, {c.name}" />
                    {:else if row.key === 'fd' && c.s?.result && !c.current}
                      <Num value={fmtShares(v)} id="scenario:{c.id}:fd_post" context="fully diluted shares after, {c.name}" />
                    {:else}{fmt(row.kind, v)}{/if}
                  </td>
                {/each}
              </tr>
            {/each}
            {#each groupsInOrder as g (g)}
              <tr class="group-row"><td colspan={cols.length + 1}>{GROUP_LABEL[g] ?? g} · FD % after</td></tr>
              {#each holders.filter((h) => h.group === g) as h (h.key)}
                <tr data-row tabindex="-1">
                  <th scope="row" class="font-medium">
                    <span class="flex items-center gap-2"><Swatch index={g === 'pool_available' ? 'pool' : h.stakeholderId ? paletteIndex(palette, seriesKey(g, h.stakeholderId)) : null} />{h.label}</span>
                  </th>
                  {#each cols as c (c.id)}
                    {@const v = pctAfter(c, h.key)}
                    {@const b = baseline && c.id !== baseline.id ? pctAfter(baseline, h.key) : null}
                    {@const delta = v !== null && b !== null ? Rational.from(v).sub(Rational.from(b)) : null}
                    {@const tone = delta ? deltaTone(delta) : 'zero'}
                    <td class="r {delta && tone !== 'zero' ? 'diff' : ''}" aria-label={delta && tone !== 'zero' ? `${fmtPct(v)}, differs from baseline by ${fmtPts(delta)}` : undefined}>
                      {#if delta && tone !== 'zero'}<span class="mr-2 text-2xs delta-{tone}">{fmtPts(delta)}</span>{/if}
                      {#if v === null}—{:else if c.s?.result && !c.current}<Num value={fmtPct(v)} id="scenario:{c.id}:holder_{h.key}_after_pct" context="{h.label} FD % after, {c.name}" />{:else}<span class="num">{fmtPct(v)}</span>{/if}
                    </td>
                  {/each}
                </tr>
              {/each}
            {/each}
          {/if}
        </tbody>
      </table>
    </section>
    <p class="text-xs text-text-muted">Cells marked with a brass rule differ from the baseline. Press <kbd class="kbd">e</kbd> on a focused number to explain it.</p>
  {/if}
</div>

<style>
  .cmp .col-h {
    min-width: 12rem;
  }
  .cmp td.diff {
    box-shadow: inset 2px 0 0 var(--color-trace-line);
    background: color-mix(in oklab, var(--color-trace-soft) 22%, transparent);
  }
  .cmp td.txt {
    font-family: var(--font-sans);
    font-size: var(--text-sm);
    letter-spacing: normal;
  }
</style>
